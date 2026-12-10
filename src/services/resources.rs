use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use laravel::process::Process;
use laravel::time::ToSpan;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Resources {
    pub host: Host,
    pub cpu: Cpu,
    pub load: [f64; 3],
    pub memory: Memory,
    pub uptime: u64,
    pub disks: Vec<Disk>,
    pub network: Network,
    pub processes: Processes,
    pub connections: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Host {
    pub name: String,
    pub os: Option<String>,
    pub kernel: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Cpu {
    pub model: Option<String>,
    pub cores: usize,
    pub usage: f64,
    pub per_core: Vec<f64>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    pub cached: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Network {
    pub received: u64,
    pub sent: u64,
    pub receive_rate: u64,
    pub send_rate: u64,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Processes {
    pub running: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CpuTimes {
    busy: u64,
    total: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Disk {
    pub mount: String,
    pub size: u64,
    pub used: u64,
    pub available: u64,
}

impl Resources {
    pub async fn read() -> Self {
        let before = earlier_sample().await;

        let (stat, dev, loadavg, meminfo, uptime, cpuinfo, tcp, tcp6, hostname, kernel, os_release, disks) = tokio::join!(
            read("/proc/stat"),
            read("/proc/net/dev"),
            read("/proc/loadavg"),
            read("/proc/meminfo"),
            read("/proc/uptime"),
            read("/proc/cpuinfo"),
            read("/proc/net/tcp"),
            read("/proc/net/tcp6"),
            read("/proc/sys/kernel/hostname"),
            read("/proc/sys/kernel/osrelease"),
            read("/etc/os-release"),
            disks(),
        );

        let after = Sample::new(&stat, &dev);
        let elapsed = after.taken.duration_since(before.taken);
        let usages: Vec<f64> = before
            .cpu
            .iter()
            .zip(&after.cpu)
            .map(|(before, after)| cpu_usage(*before, *after))
            .collect();
        let network = Network {
            received: after.received,
            sent: after.sent,
            receive_rate: per_second(after.received, before.received, elapsed),
            send_rate: per_second(after.sent, before.sent, elapsed),
        };
        remember(after);

        Self {
            host: Host {
                name: hostname.trim().to_owned(),
                os: os_name(&os_release),
                kernel: kernel.trim().to_owned(),
            },
            cpu: Cpu {
                model: cpu_model(&cpuinfo),
                cores: usages.len().saturating_sub(1).max(1),
                usage: usages.first().copied().unwrap_or(0.0),
                per_core: usages.into_iter().skip(1).collect(),
            },
            load: parse_load(&loadavg),
            memory: parse_memory(&meminfo),
            uptime: uptime
                .split_whitespace()
                .next()
                .and_then(|seconds| seconds.parse::<f64>().ok())
                .map_or(0, |seconds| seconds as u64),
            disks,
            network,
            processes: parse_processes(&loadavg),
            connections: established(&tcp) + established(&tcp6),
        }
    }
}

const SAMPLE: Duration = Duration::from_millis(250);
/// A new sample is kept at most once a second, so the older kept sample stays useful to measure against.
const MIN_SAMPLE_AGE: Duration = Duration::from_secs(1);
const MAX_SAMPLE_AGE: Duration = Duration::from_secs(60);

/// The counters that rates are measured between. The two newest are kept for the whole process,
/// so a read only waits when no kept sample is old enough.
#[derive(Debug, Clone)]
struct Sample {
    cpu: Vec<CpuTimes>,
    received: u64,
    sent: u64,
    taken: Instant,
}

/// Newest first, at most two.
static SAMPLES: Mutex<Vec<Sample>> = Mutex::new(Vec::new());

impl Sample {
    fn new(stat: &str, dev: &str) -> Self {
        let (received, sent) = network_totals(dev);

        Self {
            cpu: cpu_times(stat),
            received,
            sent,
            taken: Instant::now(),
        }
    }
}

async fn earlier_sample() -> Sample {
    let mut kept = SAMPLES.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let ages: Vec<Duration> = kept.iter().map(|sample| sample.taken.elapsed()).collect();
    if let Some(index) = usable_sample(&ages) {
        return kept.swap_remove(index);
    }

    let (stat, dev) = tokio::join!(read("/proc/stat"), read("/proc/net/dev"));
    let sample = Sample::new(&stat, &dev);
    tokio::time::sleep(SAMPLE).await;

    sample
}

fn remember(sample: Sample) {
    let mut kept = SAMPLES.lock().unwrap_or_else(PoisonError::into_inner);
    if kept
        .first()
        .is_none_or(|newest| sample.taken.duration_since(newest.taken) >= MIN_SAMPLE_AGE)
    {
        kept.insert(0, sample);
        kept.truncate(2);
    }
}

/// The index of the kept sample to measure against, given their ages from newest to oldest:
/// the newest one of at least a second, else the oldest one of at least the fresh sample time.
pub fn usable_sample(ages: &[Duration]) -> Option<usize> {
    ages.iter()
        .position(|age| (MIN_SAMPLE_AGE..=MAX_SAMPLE_AGE).contains(age))
        .or_else(|| ages.iter().rposition(|age| (SAMPLE..=MAX_SAMPLE_AGE).contains(age)))
}

/// The rate of a counter that grew from `then` to `now` in `elapsed`.
pub fn per_second(now: u64, then: u64, elapsed: Duration) -> u64 {
    if elapsed.is_zero() {
        return 0;
    }

    (now.saturating_sub(then) as f64 / elapsed.as_secs_f64()) as u64
}

async fn read(path: &str) -> String {
    tokio::fs::read_to_string(path).await.unwrap_or_default()
}

async fn disks() -> Vec<Disk> {
    let result = Process::new([
        "df", "-P", "-B1", "-x", "tmpfs", "-x", "devtmpfs", "-x", "efivarfs", "-x", "squashfs", "-x", "overlay",
    ])
    .timeout(5.seconds())
    .run()
    .await;

    match result {
        // `df` exits with 1 when one mount cannot be read, but still prints the others.
        Ok(result) => parse_df(&result.output()),
        Err(error) => {
            tracing::warn!(%error, "could not read the disk usage");

            Vec::new()
        }
    }
}

fn parse_load(text: &str) -> [f64; 3] {
    let mut load = [0.0; 3];
    for (slot, value) in load.iter_mut().zip(text.split_whitespace()) {
        *slot = value.parse().unwrap_or(0.0);
    }

    load
}

fn parse_memory(text: &str) -> Memory {
    let kilobytes = |key: &str| {
        text.lines()
            .find_map(|line| {
                line.strip_prefix(key)?
                    .trim()
                    .strip_suffix("kB")?
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0)
            * 1024
    };

    Memory {
        total: kilobytes("MemTotal:"),
        available: kilobytes("MemAvailable:"),
        cached: kilobytes("Buffers:") + kilobytes("Cached:"),
        swap_total: kilobytes("SwapTotal:"),
        swap_free: kilobytes("SwapFree:"),
    }
}

fn parse_df(output: &str) -> Vec<Disk> {
    output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.len() < 6 {
                return None;
            }

            Some(Disk {
                mount: words[5..].join(" "),
                size: words[1].parse().ok()?,
                used: words[2].parse().ok()?,
                available: words[3].parse().ok()?,
            })
        })
        .collect()
}

fn cpu_times(stat: &str) -> Vec<CpuTimes> {
    stat.lines()
        .take_while(|line| line.starts_with("cpu"))
        .map(|line| {
            let values: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|value| value.parse().ok())
                .collect();
            // Guest time is already counted in user time, so only the first eight columns add up.
            let total = values.iter().take(8).sum();
            let idle = values.get(3).copied().unwrap_or(0) + values.get(4).copied().unwrap_or(0);

            CpuTimes {
                busy: total - idle,
                total,
            }
        })
        .collect()
}

fn cpu_usage(before: CpuTimes, after: CpuTimes) -> f64 {
    let total = after.total.saturating_sub(before.total);
    if total == 0 {
        return 0.0;
    }

    let busy = after.busy.saturating_sub(before.busy) as f64 / total as f64 * 100.0;

    (busy * 10.0).round() / 10.0
}

fn cpu_model(cpuinfo: &str) -> Option<String> {
    cpuinfo.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;

        (key.trim() == "model name").then(|| value.trim().to_owned())
    })
}

fn network_totals(dev: &str) -> (u64, u64) {
    dev.lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim() != "lo")
        .fold((0, 0), |(received, sent), (_, counters)| {
            let values: Vec<u64> = counters
                .split_whitespace()
                .filter_map(|value| value.parse().ok())
                .collect();

            (
                received + values.first().copied().unwrap_or(0),
                sent + values.get(8).copied().unwrap_or(0),
            )
        })
}

fn established(tcp: &str) -> usize {
    tcp.lines()
        .skip(1)
        .filter(|line| line.split_whitespace().nth(3) == Some("01"))
        .count()
}

fn os_name(os_release: &str) -> Option<String> {
    os_release.lines().find_map(|line| {
        let value = line.strip_prefix("PRETTY_NAME=")?;

        Some(value.trim().trim_matches('"').to_owned())
    })
}

fn parse_processes(loadavg: &str) -> Processes {
    let (running, total) = loadavg
        .split_whitespace()
        .nth(3)
        .and_then(|field| field.split_once('/'))
        .unwrap_or_default();

    Processes {
        running: running.parse().unwrap_or(0),
        total: total.parse().unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT_BEFORE: &str = "cpu  100 0 100 700 100 0 0 0 0 0
cpu0 50 0 50 350 50 0 0 0 0 0
cpu1 50 0 50 350 50 0 0 0 0 0
intr 1 2 3
";

    const STAT_AFTER: &str = "cpu  250 0 150 800 100 0 0 0 0 0
cpu0 150 0 100 350 50 0 0 0 0 0
cpu1 100 0 50 450 50 0 0 0 0 0
intr 1 2 3
";

    #[test]
    fn cpu_usage_is_the_busy_share_between_two_samples() {
        let before = cpu_times(STAT_BEFORE);
        let after = cpu_times(STAT_AFTER);

        assert_eq!(before.len(), 3, "the total and one line per core");
        assert_eq!(cpu_usage(before[0], after[0]), 66.7);
        assert_eq!(cpu_usage(before[1], after[1]), 100.0);
        assert_eq!(cpu_usage(before[2], after[2]), 33.3);
    }

    #[test]
    fn cpu_usage_is_zero_when_no_time_passed() {
        let times = cpu_times(STAT_BEFORE);

        assert_eq!(cpu_usage(times[0], times[0]), 0.0);
    }

    #[test]
    fn the_cpu_model_comes_from_cpuinfo() {
        let cpuinfo =
            "processor\t: 0\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 9 7950X3D 16-Core Processor\n";

        assert_eq!(
            cpu_model(cpuinfo).as_deref(),
            Some("AMD Ryzen 9 7950X3D 16-Core Processor")
        );
        assert_eq!(cpu_model("processor\t: 0\n"), None);
    }

    #[test]
    fn memory_includes_cache_and_swap() {
        let meminfo = "MemTotal:       16000 kB
MemFree:         1000 kB
MemAvailable:    6000 kB
Buffers:          500 kB
Cached:          3000 kB
SwapCached:       100 kB
SwapTotal:       8000 kB
SwapFree:        7000 kB
";

        assert_eq!(
            parse_memory(meminfo),
            Memory {
                total: 16000 * 1024,
                available: 6000 * 1024,
                cached: 3500 * 1024,
                swap_total: 8000 * 1024,
                swap_free: 7000 * 1024,
            }
        );
    }

    #[test]
    fn network_totals_skip_the_loopback() {
        let dev = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 9999999     100    0    0    0     0          0         0  9999999     100    0    0    0     0       0          0
  eth0:    1000      10    0    0    0     0          0         0     2000      20    0    0    0     0       0          0
  eth1:     500       5    0    0    0     0          0         0      700       7    0    0    0     0       0          0
";

        assert_eq!(network_totals(dev), (1500, 2700));
    }

    #[test]
    fn open_connections_count_only_established_ones() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1 1
   1: 0100007F:1F90 0100007F:D2F4 01 00000000:00000000 00:00000000 00000000  1000        0 2 1
   2: 0100007F:1F90 0100007F:D2F6 01 00000000:00000000 00:00000000 00000000  1000        0 3 1
   3: 0100007F:1F90 0100007F:D2F8 06 00000000:00000000 00:00000000 00000000  1000        0 4 1
";

        assert_eq!(established(tcp), 2);
    }

    #[test]
    fn the_os_name_is_the_pretty_name() {
        let os_release = "NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\n";

        assert_eq!(os_name(os_release).as_deref(), Some("Debian GNU/Linux 13 (trixie)"));
        assert_eq!(os_name("ID=debian\n"), None);
    }

    #[test]
    fn processes_come_from_the_load_average_file() {
        assert_eq!(
            parse_processes("0.50 0.40 0.30 3/1234 98765\n"),
            Processes {
                running: 3,
                total: 1234
            }
        );
    }
}
