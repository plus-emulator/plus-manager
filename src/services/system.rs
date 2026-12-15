use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::config::emulator::EmulatorConfig;
use crate::config::server::ServicesConfig;
use crate::services::rcon::Rcon;

const LOG_LINES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceState {
    Running,
    Stopped,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum PowerAction {
    Start,
    Stop,
    Restart,
}

impl PowerAction {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct EmulatorStatus {
    pub service: ServiceState,
    pub rcon: bool,
}

impl EmulatorStatus {
    pub async fn check(service: &ServiceManager, rcon: &Rcon) -> Self {
        let (service, rcon) = tokio::join!(service.state(service.emulator()), rcon.is_reachable());

        Self { service, rcon }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Service {
    pub name: String,
    pub label: String,
    #[serde(skip)]
    pub can_stop: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ServiceError(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceHost {
    Systemd,
    Windows,
}

impl ServiceHost {
    pub fn current() -> Self {
        if cfg!(windows) { Self::Windows } else { Self::Systemd }
    }
}

enum Control {
    Command(Vec<String>),
    Systemd,
    Windows,
}

pub struct ServiceManager {
    control: Control,
    services: Vec<Service>,
    emulator: String,
}

#[singleton]
async fn service_manager(
    services: Section<ServicesConfig>,
    config: Section<EmulatorConfig>,
) -> laravel::Result<ServiceManager> {
    Ok(ServiceManager::new(
        ServicesConfig::clone(&services),
        EmulatorConfig::clone(&config),
    ))
}

impl ServiceManager {
    pub fn new(services: ServicesConfig, emulator: EmulatorConfig) -> Self {
        Self::on(ServiceHost::current(), services, emulator)
    }

    pub fn on(host: ServiceHost, services: ServicesConfig, emulator: EmulatorConfig) -> Self {
        let control = match (super::command_args(services.control_command.as_deref()), host) {
            (Some(command), _) => Control::Command(command),
            (None, ServiceHost::Systemd) => Control::Systemd,
            (None, ServiceHost::Windows) => Control::Windows,
        };

        let keep_running: Vec<&str> = services.keep_running.split(',').map(str::trim).collect();

        Self {
            services: parse_services(&services.services, &keep_running),
            control,
            emulator: emulator.service,
        }
    }

    pub fn emulator(&self) -> &str {
        &self.emulator
    }

    pub fn services(&self) -> &[Service] {
        &self.services
    }

    pub fn find(&self, name: &str) -> Option<&Service> {
        self.services.iter().find(|service| service.name == name)
    }

    pub fn is_emulator(&self, name: &str) -> bool {
        match self.control {
            Control::Systemd => {
                name.strip_suffix(".service").unwrap_or(name)
                    == self.emulator.strip_suffix(".service").unwrap_or(&self.emulator)
            }
            Control::Command(_) | Control::Windows => name == self.emulator,
        }
    }

    fn command(&self, verb: &str, name: &str) -> Result<Vec<String>, ServiceError> {
        if !valid_service_name(name) {
            return Err(ServiceError("Set EMULATOR_SERVICE to a valid service name.".to_owned()));
        }

        match &self.control {
            Control::Command(command) => Ok(command
                .iter()
                .cloned()
                .chain([verb.to_owned(), name.to_owned()])
                .collect()),
            Control::Systemd => Ok(systemd_command(verb, name)),
            Control::Windows => windows_command(verb, name),
        }
    }

    pub async fn state(&self, name: &str) -> ServiceState {
        let Ok(command) = self.command("status", name) else {
            return ServiceState::Unknown;
        };
        let result = Process::new(command).timeout(5.seconds()).run().await;

        match (result, &self.control) {
            (Ok(result), Control::Command(_)) => {
                if result.successful() {
                    ServiceState::Running
                } else {
                    ServiceState::Stopped
                }
            }
            (Ok(result), Control::Systemd) => match result.output().trim() {
                "active" | "activating" => ServiceState::Running,
                "inactive" | "failed" | "deactivating" => ServiceState::Stopped,
                _ => ServiceState::Unknown,
            },
            (Ok(result), Control::Windows) => match result.output().trim() {
                "Running" | "StartPending" => ServiceState::Running,
                "Stopped" | "StopPending" => ServiceState::Stopped,
                _ => ServiceState::Unknown,
            },
            (Err(error), _) => {
                tracing::warn!(%error, service = name, "could not read the service state");

                ServiceState::Unknown
            }
        }
    }

    pub async fn run(&self, name: &str, action: PowerAction) -> Result<(), ServiceError> {
        let verb = action.verb();
        let result = Process::new(self.command(verb, name)?)
            .timeout(2.minutes())
            .run()
            .await
            .map_err(|error| ServiceError(format!("The {verb} command for {name} could not run: {error}")))?;

        if result.successful() {
            return Ok(());
        }

        Err(ServiceError(super::command_failure(
            &result.error_output(),
            format!("The {verb} command for {name} failed."),
        )))
    }

    pub async fn logs(&self, name: &str) -> Result<String, ServiceError> {
        let result = Process::new(self.command("logs", name)?)
            .timeout(10.seconds())
            .run()
            .await
            .map_err(|error| ServiceError(format!("The log of {name} could not be read: {error}")))?;

        if !result.successful() {
            return Err(ServiceError(super::command_failure(
                &result.error_output(),
                format!("The log of {name} could not be read."),
            )));
        }

        let output = result.output();
        let lines: Vec<&str> = output.lines().collect();
        let tail = &lines[lines.len().saturating_sub(LOG_LINES)..];
        let mut log = tail.join("\n");
        if output.ends_with('\n') && !log.is_empty() {
            log.push('\n');
        }

        Ok(log)
    }
}

fn systemd_command(verb: &str, name: &str) -> Vec<String> {
    let lines = LOG_LINES.to_string();
    let words: Vec<&str> = match verb {
        "status" => vec!["systemctl", "is-active", name],
        "logs" => vec!["journalctl", "-u", name, "-n", &lines, "--no-pager"],
        _ => vec!["systemctl", verb, name],
    };
    words.into_iter().map(str::to_owned).collect()
}

fn windows_command(verb: &str, name: &str) -> Result<Vec<String>, ServiceError> {
    let script = match verb {
        "logs" => return Err(ServiceError("Service logs are not available on Windows.".to_owned())),
        "status" => format!("(Get-Service -Name '{name}' -ErrorAction Stop).Status"),
        _ => {
            let cmdlet = match verb {
                "start" => "Start-Service",
                "stop" => "Stop-Service",
                _ => "Restart-Service",
            };
            format!(
                "try {{ {cmdlet} -Name '{name}' -ErrorAction Stop }} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
            )
        }
    };
    Ok(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", &script]
        .map(str::to_owned)
        .to_vec())
}

fn valid_service_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
}

fn parse_services(list: &str, keep_running: &[&str]) -> Vec<Service> {
    super::config_pairs("SERVICES", list, |name, label| {
        (valid_service_name(name) && !label.is_empty()).then(|| Service {
            name: name.to_owned(),
            label: label.to_owned(),
            can_stop: !keep_running.contains(&name),
        })
    })
}
