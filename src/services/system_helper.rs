use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use super::firewall::{Protocol, RuleAction, valid_comment, valid_ports, valid_source};
use super::maintenance::Action;
use super::nginx::valid_domain;

pub const DEFAULT_PIPE: &str = r"\\.\pipe\plus-manager-system";
pub const FIREWALL_GROUP: &str = "Plus Manager";
pub const DEFAULT_RULE_NAME: &str = "Plus Manager rule";
const RULE_PREFIX: &str = "PlusManager-";
const SITE_PREFIX: &str = "Plus Manager ";
#[cfg(windows)]
const READ_WRITE_WITHOUT_NEW_INSTANCE: &str = "0x12019b";
#[cfg(windows)]
const MAX_LINE_BYTES: u64 = 64 * 1024;
const REFUSED: &str = "The system helper does not accept this request.";
const WINDOWS_RESTORE: &str = "Restore backups on the server with plusemu-update -Rollback.";

#[derive(Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    FirewallStatus,
    FirewallRules,
    FirewallAdd {
        action: RuleAction,
        protocol: Protocol,
        port: String,
        #[serde(default)]
        from: Option<String>,
        #[serde(default)]
        comment: Option<String>,
    },
    FirewallDelete {
        name: String,
    },
    FirewallEnable,
    Sites,
    SiteAdd {
        domain: String,
        port: u16,
    },
    SiteDelete {
        domain: String,
    },
    MaintenanceStatus,
    MaintenanceStart {
        action: Action,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reply {
    Ok(Value),
    Error(String),
}

#[derive(Serialize, Deserialize)]
pub struct HelperSite {
    pub domain: String,
    pub port: Option<u16>,
    pub bindings: Vec<String>,
    pub running: bool,
}

#[derive(Deserialize)]
struct IisSite {
    name: String,
    state: String,
    bindings: Vec<String>,
}

pub struct Helper {
    state_dir: PathBuf,
    sites_dir: PathBuf,
    job: Mutex<Option<JoinHandle<()>>>,
}

impl Helper {
    pub fn new(state_dir: PathBuf, sites_dir: PathBuf) -> Self {
        Self {
            state_dir,
            sites_dir,
            job: Mutex::new(None),
        }
    }

    pub async fn handle(&self, line: &str) -> String {
        let reply = match serde_json::from_str::<Request>(line) {
            Ok(request) => match self.run(request).await {
                Ok(value) => Reply::Ok(value),
                Err(error) => Reply::Error(error),
            },
            Err(_) => Reply::Error(REFUSED.to_owned()),
        };
        serde_json::to_string(&reply).unwrap_or_default()
    }

    async fn run(&self, request: Request) -> Result<Value, String> {
        match request {
            Request::FirewallStatus => powershell_json(FIREWALL_STATUS, []).await,
            Request::FirewallRules => {
                powershell_json(FIREWALL_RULES, [("PLUS_GROUP", FIREWALL_GROUP.to_owned())]).await
            }
            Request::FirewallAdd {
                action,
                protocol,
                port,
                from,
                comment,
            } => add_rule(action, protocol, &port, from, comment).await,
            Request::FirewallDelete { name } => {
                if !manager_rule(&name) {
                    return Err(REFUSED.to_owned());
                }
                powershell(
                    FIREWALL_DELETE,
                    [("PLUS_NAME", name), ("PLUS_GROUP", FIREWALL_GROUP.to_owned())],
                )
                .await?;
                Ok(Value::Null)
            }
            Request::FirewallEnable => powershell(FIREWALL_ENABLE, []).await.map(|_| Value::Null),
            Request::Sites => self.sites().await,
            Request::SiteAdd { domain, port } => {
                if !valid_domain(&domain) || port == 0 {
                    return Err(REFUSED.to_owned());
                }
                let mut values = self.site_values(&domain);
                values.push(("PLUS_PORT", port.to_string()));
                powershell(&format!("{KEEP_IIS_BACKUPS}{SITES_FOLDER}{SITE_ADD}"), values)
                    .await
                    .map(|_| Value::Null)
            }
            Request::SiteDelete { domain } => {
                if !valid_domain(&domain) {
                    return Err(REFUSED.to_owned());
                }
                powershell(
                    &format!("{KEEP_IIS_BACKUPS}{SITES_FOLDER}{SITE_DELETE}"),
                    self.site_values(&domain),
                )
                .await
                .map(|_| Value::Null)
            }
            Request::MaintenanceStatus => Ok(self.maintenance_status().await),
            Request::MaintenanceStart { action } => self.start(action).await.map(|_| Value::Null),
        }
    }

    fn site_values(&self, domain: &str) -> Vec<(&'static str, String)> {
        vec![
            ("PLUS_DOMAIN", domain.to_owned()),
            ("PLUS_SITE", format!("{SITE_PREFIX}{domain}")),
            (
                "PLUS_FOLDER",
                self.sites_dir.join(domain).to_string_lossy().into_owned(),
            ),
            ("PLUS_SITES", self.sites_dir.to_string_lossy().into_owned()),
        ]
    }

    async fn sites(&self) -> Result<Value, String> {
        let listed: Vec<IisSite> =
            serde_json::from_value(powershell_json(SITES, [("PLUS_PREFIX", SITE_PREFIX.to_owned())]).await?)
                .map_err(|_| "IIS gave an unexpected site list.".to_owned())?;
        let sites: Vec<HelperSite> = listed
            .into_iter()
            .filter_map(|site| {
                let domain = site
                    .name
                    .strip_prefix(SITE_PREFIX)
                    .filter(|domain| valid_domain(domain))?;
                Some(HelperSite {
                    domain: domain.to_owned(),
                    port: target_port(&self.sites_dir.join(domain).join("web.config")),
                    bindings: site.bindings,
                    running: site.state == "Started",
                })
            })
            .collect();
        Ok(json!(sites))
    }

    fn job_file(&self) -> PathBuf {
        self.state_dir.join("manager-maintenance.json")
    }

    async fn maintenance_status(&self) -> Value {
        let running = self.job.lock().await.as_ref().is_some_and(|job| !job.is_finished());
        let mut last: Value = std::fs::read_to_string(self.job_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        if last["state"] == "running" && !running {
            last["state"] = json!("interrupted");
        }
        json!({
            "actions": ["check", "update", "backup"],
            "selective": false,
            "r2": self.state_dir.join("r2.conf").is_file(),
            "recover": false,
            "backups": backups(&self.state_dir.join("backups").join("nightly")),
            "last": last,
        })
    }

    async fn start(&self, action: Action) -> Result<(), String> {
        let (script, arguments): (&str, &[&str]) = match action {
            Action::Check => ("plusemu-update.ps1", &["-Check"]),
            Action::Update => ("plusemu-update.ps1", &["-Yes"]),
            Action::Backup => ("plusemu-backup.ps1", &[]),
            Action::Restore | Action::Assets | Action::Recover => return Err(WINDOWS_RESTORE.to_owned()),
        };
        let mut job = self.job.lock().await;
        if job.as_ref().is_some_and(|job| !job.is_finished()) {
            return Err("Another job is running. Wait for it to finish.".to_owned());
        }
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let record = json!({"action": action, "state": "running", "started": started});
        write_job(&self.job_file(), &record).map_err(|error| format!("The job could not be saved: {error}"))?;

        let mut command: Vec<String> = [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ]
        .map(str::to_owned)
        .to_vec();
        command.push(self.state_dir.join(script).to_string_lossy().into_owned());
        command.extend(arguments.iter().map(|argument| (*argument).to_owned()));
        let file = self.job_file();
        *job = Some(laravel::task::spawn(async move {
            let result = Process::new(command).timeout(3.hours()).run().await;
            let state = match result {
                Ok(result) if result.successful() && matches!(action, Action::Check) => {
                    let output = result.output();
                    if output.contains("Install the update with:") {
                        "available"
                    } else if output.contains("Everything is up to date.") {
                        "current"
                    } else {
                        "failed"
                    }
                }
                Ok(result) if result.successful() => "succeeded",
                _ => "failed",
            };
            let mut record = record;
            record["state"] = json!(state);
            if let Err(error) = write_job(&file, &record) {
                tracing::warn!(%error, "could not save the maintenance job");
            }
        }));
        Ok(())
    }
}

fn write_job(file: &Path, record: &Value) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let next = file.with_extension("tmp");
    std::fs::write(&next, record.to_string())?;
    std::fs::rename(next, file)
}

fn backups(nightly: &Path) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(nightly) else {
        return Vec::new();
    };
    let mut found: Vec<Value> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let id = entry
                .file_name()
                .to_str()
                .filter(|id| installer_backup_id(id))?
                .to_owned();
            entry.path().join("database.sql.gz").is_file().then_some(())?;
            let bytes: u64 = std::fs::read_dir(entry.path())
                .ok()?
                .flatten()
                .filter_map(|file| file.metadata().ok().filter(|meta| meta.is_file()))
                .map(|meta| meta.len())
                .sum();
            Some(json!({"id": id, "bytes": bytes, "assets": false}))
        })
        .collect();
    found.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    found
}

fn installer_backup_id(id: &str) -> bool {
    id.len() == 19
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 15 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn target_port(config: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(config).ok()?;
    let start = text.find("http://127.0.0.1:")? + "http://127.0.0.1:".len();
    let digits: String = text[start..].chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn manager_rule(name: &str) -> bool {
    name.strip_prefix(RULE_PREFIX)
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn new_rule_name() -> String {
    let digest = sha2::Sha256::digest(laravel::str::random(32));
    format!("{RULE_PREFIX}{}", hex::encode(&digest[..8]))
}

async fn add_rule(
    action: RuleAction,
    protocol: Protocol,
    port: &str,
    from: Option<String>,
    comment: Option<String>,
) -> Result<Value, String> {
    let action = match action {
        RuleAction::Allow => "Allow",
        RuleAction::Deny => "Block",
        RuleAction::Reject | RuleAction::Limit => {
            return Err("Windows Firewall has no reject or limit rules. Use allow or deny.".to_owned());
        }
    };
    let protocol = match protocol {
        Protocol::Tcp => "TCP",
        Protocol::Udp => "UDP",
        Protocol::Any => return Err("Choose TCP or UDP for a Windows Firewall rule.".to_owned()),
    };
    if !valid_ports(port)
        || from.as_deref().is_some_and(|from| !valid_source(from))
        || comment.as_deref().is_some_and(|comment| !valid_comment(comment))
    {
        return Err(REFUSED.to_owned());
    }
    let name = new_rule_name();
    powershell(
        FIREWALL_ADD,
        [
            ("PLUS_NAME", name.clone()),
            ("PLUS_GROUP", FIREWALL_GROUP.to_owned()),
            ("PLUS_ACTION", action.to_owned()),
            ("PLUS_PROTOCOL", protocol.to_owned()),
            ("PLUS_PORTS", port.replace(':', "-")),
            ("PLUS_REMOTE", from.unwrap_or_else(|| "Any".to_owned())),
            ("PLUS_COMMENT", comment.unwrap_or_else(|| DEFAULT_RULE_NAME.to_owned())),
        ],
    )
    .await?;
    Ok(json!({"name": name}))
}

pub(crate) fn powershell_process(script: &str) -> Process {
    let full = format!(
        "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\n[Console]::OutputEncoding = [Text.Encoding]::UTF8\ntry {{\n{script}\n}} catch {{\n[Console]::Error.WriteLine($_.Exception.Message)\nexit 1\n}}\n"
    );
    let utf16: Vec<u8> = full.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    Process::new([
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        &encoded,
    ])
    .remove_env("PSModulePath")
}

async fn powershell(script: &str, values: impl IntoIterator<Item = (&'static str, String)>) -> Result<String, String> {
    let result = powershell_process(script)
        .envs(values)
        .timeout(2.minutes())
        .run()
        .await
        .map_err(|error| format!("PowerShell could not run: {error}"))?;
    if result.successful() {
        return Ok(result.output().into_owned());
    }
    Err(super::command_failure(
        &result.error_output(),
        "The Windows command failed.".to_owned(),
    ))
}

async fn powershell_json(
    script: &str,
    values: impl IntoIterator<Item = (&'static str, String)>,
) -> Result<Value, String> {
    let output = powershell(script, values).await?;
    serde_json::from_str(output.trim()).map_err(|_| "Windows gave an unexpected answer.".to_owned())
}

pub struct HelperClient {
    pipe: String,
}

impl HelperClient {
    pub fn new(pipe: impl Into<String>) -> Self {
        Self { pipe: pipe.into() }
    }

    pub async fn send<T: DeserializeOwned>(&self, request: &Request) -> Result<T, String> {
        let line = serde_json::to_string(request).map_err(|error| error.to_string())?;
        let answer = tokio::time::timeout(std::time::Duration::from_secs(180), exchange(&self.pipe, line))
            .await
            .map_err(|_| "The system helper did not answer in time.".to_owned())?
            .map_err(|error| format!("The system helper could not be reached: {error}"))?;
        match serde_json::from_str::<Reply>(&answer) {
            Ok(Reply::Ok(value)) => {
                serde_json::from_value(value).map_err(|_| "The system helper gave an unexpected answer.".to_owned())
            }
            Ok(Reply::Error(error)) => Err(error),
            Err(_) => Err("The system helper gave an unexpected answer.".to_owned()),
        }
    }
}

#[cfg(not(windows))]
async fn exchange(_pipe: &str, _line: String) -> std::io::Result<String> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "the system helper runs only on Windows",
    ))
}

#[cfg(windows)]
async fn exchange(pipe: &str, line: String) -> std::io::Result<String> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ClientOptions;

    const PIPE_MISSING: i32 = 2;
    const PIPE_BUSY: i32 = 231;
    let mut attempts = 0;
    let mut client = loop {
        match ClientOptions::new().open(pipe) {
            Ok(client) => break client,
            Err(error) if matches!(error.raw_os_error(), Some(PIPE_BUSY | PIPE_MISSING)) && attempts < 50 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            Err(error) => return Err(error),
        }
    };
    client.write_all(line.as_bytes()).await?;
    client.write_all(b"\n").await?;
    let mut answer = String::new();
    BufReader::new(&mut client)
        .take(MAX_LINE_BYTES)
        .read_line(&mut answer)
        .await?;
    Ok(answer)
}

#[cfg(windows)]
pub async fn serve(helper: std::sync::Arc<Helper>, pipe: &str, client_sid: &str) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    let valid_sid = client_sid.strip_prefix("S-1-").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    });
    if !valid_sid {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "use the SID of the Manager account, such as S-1-5-80-...",
        ));
    }
    let mut security = windows::PipeSecurity::new(&format!(
        "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;{READ_WRITE_WITHOUT_NEW_INSTANCE};;;{client_sid})"
    ))?;
    let create = |first: bool, security: &mut windows::PipeSecurity| -> std::io::Result<NamedPipeServer> {
        // SAFETY: the attributes point to a security descriptor that lives as long as `security`.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(pipe, security.attributes())
        }
    };
    let mut server = create(true, &mut security)?;
    loop {
        server.connect().await?;
        let connected = std::mem::replace(&mut server, create(false, &mut security)?);
        let helper = helper.clone();
        laravel::task::spawn(async move {
            if let Err(error) = answer(&helper, connected).await {
                tracing::warn!(%error, "the system helper could not answer");
            }
        });
    }
}

#[cfg(windows)]
async fn answer(
    helper: &Helper,
    mut connection: tokio::net::windows::named_pipe::NamedPipeServer,
) -> std::io::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    let mut line = String::new();
    BufReader::new(&mut connection)
        .take(MAX_LINE_BYTES)
        .read_line(&mut line)
        .await?;
    let mut reply = helper.handle(line.trim_end()).await;
    reply.push('\n');
    connection.write_all(reply.as_bytes()).await?;
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        (&mut connection).take(MAX_LINE_BYTES).read_to_end(&mut rest),
    )
    .await;
    Ok(())
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

    pub struct PipeSecurity {
        descriptor: PSECURITY_DESCRIPTOR,
        attributes: SECURITY_ATTRIBUTES,
    }

    // SAFETY: the descriptor is only read by the system and freed once on drop.
    unsafe impl Send for PipeSecurity {}

    impl PipeSecurity {
        pub fn new(sddl: &str) -> std::io::Result<Self> {
            let wide: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: `wide` is a NUL-terminated UTF-16 string and `descriptor` receives a LocalAlloc pointer.
            let converted = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    wide.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    std::ptr::null_mut(),
                )
            };
            if converted == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self {
                descriptor,
                attributes: SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor,
                    bInheritHandle: 0,
                },
            })
        }

        pub fn attributes(&mut self) -> *mut c_void {
            (&raw mut self.attributes).cast()
        }
    }

    impl Drop for PipeSecurity {
        fn drop(&mut self) {
            // SAFETY: the descriptor came from LocalAlloc in ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe { LocalFree(self.descriptor) };
        }
    }
}

const FIREWALL_STATUS: &str = r#"
$profiles = @(Get-NetFirewallProfile)
$incoming = if (@($profiles | Where-Object { "$($_.DefaultInboundAction)" -eq 'Allow' }).Count) { 'allow' } else { 'deny' }
$outgoing = if (@($profiles | Where-Object { "$($_.DefaultOutboundAction)" -eq 'Block' }).Count) { 'deny' } else { 'allow' }
$active = @($profiles | Where-Object { "$($_.Enabled)" -ne 'True' }).Count -eq 0
ConvertTo-Json -Compress -InputObject ([ordered]@{ active = $active; incoming = $incoming; outgoing = $outgoing })
"#;

const FIREWALL_RULES: &str = r#"
$rules = @(Get-NetFirewallRule -Group $env:PLUS_GROUP -ErrorAction SilentlyContinue | ForEach-Object {
    $ports = $_ | Get-NetFirewallPortFilter
    $addresses = $_ | Get-NetFirewallAddressFilter
    [ordered]@{
        name = $_.Name
        action = "$($_.Action)"
        direction = "$($_.Direction)"
        protocol = "$($ports.Protocol)"
        ports = @($ports.LocalPort | ForEach-Object { "$_" })
        remote = @($addresses.RemoteAddress | ForEach-Object { "$_" })
        comment = $_.DisplayName
    }
})
ConvertTo-Json -Compress -Depth 4 -InputObject $rules
"#;

const FIREWALL_ADD: &str = r#"
New-NetFirewallRule -Name $env:PLUS_NAME -DisplayName $env:PLUS_COMMENT -Group $env:PLUS_GROUP -Direction Inbound -Profile Any `
    -Action $env:PLUS_ACTION -Protocol $env:PLUS_PROTOCOL -LocalPort ($env:PLUS_PORTS -split ',') `
    -RemoteAddress ($env:PLUS_REMOTE -split ',') | Out-Null
"#;

const FIREWALL_DELETE: &str = r#"
$rule = Get-NetFirewallRule -Name $env:PLUS_NAME -ErrorAction SilentlyContinue
if (-not $rule) { throw 'This rule does not exist any more. Reload the page.' }
if ($rule.Group -ne $env:PLUS_GROUP) { throw 'Plus Manager changes only the rules in its own group.' }
Remove-NetFirewallRule -Name $env:PLUS_NAME
"#;

const FIREWALL_ENABLE: &str = "Set-NetFirewallProfile -All -Enabled True";

const SITES: &str = r#"
Import-Module WebAdministration
$sites = @(Get-Website | Where-Object { $_.Name.StartsWith($env:PLUS_PREFIX) } | ForEach-Object {
    [ordered]@{
        name = $_.Name
        state = "$($_.State)"
        bindings = @($_.bindings.Collection | ForEach-Object { "$($_.protocol) $($_.bindingInformation)" })
    }
})
ConvertTo-Json -Compress -Depth 4 -InputObject $sites
"#;

const KEEP_IIS_BACKUPS: &str = r#"
function Save-IisBackup {
    Backup-WebConfiguration -Name ('PlusManager-' + [DateTime]::UtcNow.ToString('yyyyMMddHHmmssfff')) | Out-Null
    Get-WebConfigurationBackup | Where-Object { $_.Name -like 'PlusManager-*' } | Sort-Object Name -Descending |
        Select-Object -Skip 30 | ForEach-Object { Remove-WebConfigurationBackup -Name $_.Name }
}
"#;

const SITES_FOLDER: &str = r#"
function Assert-SitesFolder {
    foreach ($path in $env:PLUS_SITES, $env:PLUS_FOLDER) {
        $item = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        if ($item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "$path is a link. Remove it and try again." }
    }
}
"#;

const SITE_ADD: &str = r#"
Import-Module WebAdministration
$domain = $env:PLUS_DOMAIN
$site = $env:PLUS_SITE
$folder = $env:PLUS_FOLDER
if (-not (Test-Path -LiteralPath $env:PLUS_SITES)) { New-Item -ItemType Directory -Path $env:PLUS_SITES | Out-Null }
Assert-SitesFolder
& icacls.exe $env:PLUS_SITES /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-32-568:(OI)(CI)RX' /Q | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'The IIS sites folder could not be protected.' }
if (Get-WebBinding -HostHeader $domain) { throw 'Another IIS site already uses this domain.' }
if ((Get-Website -Name $site) -or (Test-Path "IIS:\AppPools\$site") -or (Test-Path $folder)) {
    throw "An IIS site, pool or folder for $domain already exists. Check IIS first."
}
Save-IisBackup
$variables = 'system.webServer/rewrite/allowedServerVariables'
$apphost = 'MACHINE/WEBROOT/APPHOST'
if (-not (Get-WebConfiguration -PSPath $apphost -Filter "$variables/add[@name='HTTP_X_FORWARDED_PROTO']")) {
    Add-WebConfigurationProperty -PSPath $apphost -Filter $variables -Name '.' -Value @{ name = 'HTTP_X_FORWARDED_PROTO' }
}
$config = @"
<configuration>
  <system.webServer>
    <rewrite><rules><rule name="Plus Manager proxy" stopProcessing="true">
      <match url="(.*)" />
      <conditions><add input="{CACHE_URL}" pattern="^(https?)://" /></conditions>
      <serverVariables><set name="HTTP_X_FORWARDED_PROTO" value="{C:1}" /></serverVariables>
      <action type="Rewrite" url="http://127.0.0.1:$($env:PLUS_PORT)/{R:1}" />
    </rule></rules></rewrite>
  </system.webServer>
</configuration>
"@
try {
    New-Item -ItemType Directory -Path $folder | Out-Null
    [IO.File]::WriteAllText((Join-Path $folder 'web.config'), $config, (New-Object Text.UTF8Encoding $false))
    New-WebAppPool -Name $site | Out-Null
    Set-ItemProperty "IIS:\AppPools\$site" -Name managedRuntimeVersion -Value ''
    New-Website -Name $site -ApplicationPool $site -PhysicalPath $folder -Port 80 -HostHeader $domain | Out-Null
    $parent = $domain.Substring($domain.IndexOf('.') + 1)
    $store = New-Object Security.Cryptography.X509Certificates.X509Store('My', 'LocalMachine')
    $store.Open('ReadOnly')
    $certificate = @($store.Certificates) | Where-Object {
        $names = @($_.Extensions | Where-Object { $_.Oid.Value -eq '2.5.29.17' } | ForEach-Object {
            [regex]::Matches($_.Format($false), 'DNS Name=([^,\s]+)') | ForEach-Object { $_.Groups[1].Value }
        })
        $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) -and ($names -contains $domain -or $names -contains "*.$parent")
    } | Sort-Object NotAfter -Descending | Select-Object -First 1
    $store.Close()
    if ($certificate) {
        New-WebBinding -Name $site -Protocol https -Port 443 -HostHeader $domain -SslFlags 1
        (Get-WebBinding -Name $site -Protocol https -Port 443 -HostHeader $domain).AddSslCertificate($certificate.Thumbprint, 'My')
    }
    if ((Get-Website -Name $site).State -ne 'Started') { Start-Website -Name $site }
    $answer = (& curl.exe -s --max-time 15 -H "Host: $domain" http://127.0.0.1/) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw "IIS did not answer for $domain." }
    if ($answer -match 'HTTP Error (500\.(19|50|52)|404\.4|503)') { throw "IIS refused the new site: $($Matches[0])." }
} catch {
    $reason = $_.Exception.Message
    if (Get-Website -Name $site) { Remove-Website -Name $site }
    if (Test-Path "IIS:\AppPools\$site") { Remove-WebAppPool -Name $site }
    if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
    throw "The site was not added. $reason"
}
"#;

const SITE_DELETE: &str = r#"
Import-Module WebAdministration
$site = $env:PLUS_SITE
if (-not (Get-Website -Name $site)) { throw 'This site changed. Reload the page and try again.' }
Assert-SitesFolder
Save-IisBackup
Remove-Website -Name $site
if (Test-Path "IIS:\AppPools\$site") { Remove-WebAppPool -Name $site }
if (Test-Path $env:PLUS_FOLDER) { Remove-Item $env:PLUS_FOLDER -Recurse -Force }
"#;
