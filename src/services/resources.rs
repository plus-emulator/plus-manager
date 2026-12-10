use laravel::process::Process;
use laravel::time::ToSpan;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Resources {
    pub load: [f64; 3],
    pub cpus: usize,
    pub memory: Memory,
    pub uptime: u64,
    pub disks: Vec<Disk>,
}

#[derive(Debug, Default, Serialize)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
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
        let (loadavg, meminfo, uptime, disks) = tokio::join!(
            tokio::fs::read_to_string("/proc/loadavg"),
            tokio::fs::read_to_string("/proc/meminfo"),
            tokio::fs::read_to_string("/proc/uptime"),
            disks(),
        );

        Self {
            load: loadavg.map(|text| parse_load(&text)).unwrap_or_default(),
            cpus: std::thread::available_parallelism().map_or(1, usize::from),
            memory: meminfo.map(|text| parse_memory(&text)).unwrap_or_default(),
            uptime: uptime
                .ok()
                .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
                .map_or(0, |seconds| seconds as u64),
            disks,
        }
    }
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
