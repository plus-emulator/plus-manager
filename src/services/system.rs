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
    /// False when the panel needs the service, so it may only be started and restarted.
    #[serde(skip)]
    pub can_stop: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ServiceError(pub String);

/// Controls hotel services through `laravel::process`, so tests fake it with `process::fake()`.
/// A host without systemd sets a control command that takes an action and the service name.
pub struct ServiceManager {
    control_command: Option<Vec<String>>,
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
        let control_command = services
            .control_command
            .map(|command| command.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
            .filter(|command| !command.is_empty());

        let keep_running: Vec<&str> = services.keep_running.split(',').map(str::trim).collect();

        Self {
            services: parse_services(&services.services, &keep_running),
            control_command,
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

    fn command(&self, verb: &str, name: &str) -> Vec<String> {
        if let Some(command) = &self.control_command {
            return command
                .iter()
                .cloned()
                .chain([verb.to_owned(), name.to_owned()])
                .collect();
        }

        let words: Vec<&str> = match verb {
            "status" => vec!["systemctl", "is-active", name],
            "logs" => vec!["journalctl", "-u", name, "-n", "200", "--no-pager"],
            _ => vec!["systemctl", verb, name],
        };
        words.into_iter().map(str::to_owned).collect()
    }

    /// A control command reports a running service with exit code 0.
    /// `systemctl is-active` exits with 3 for a stopped unit, so its output is read instead.
    pub async fn state(&self, name: &str) -> ServiceState {
        let result = Process::new(self.command("status", name))
            .timeout(5.seconds())
            .run()
            .await;

        match result {
            Ok(result) if self.control_command.is_some() => {
                if result.successful() {
                    ServiceState::Running
                } else {
                    ServiceState::Stopped
                }
            }
            Ok(result) => match result.output().trim() {
                "active" | "activating" => ServiceState::Running,
                "inactive" | "failed" | "deactivating" => ServiceState::Stopped,
                _ => ServiceState::Unknown,
            },
            Err(error) => {
                tracing::warn!(%error, service = name, "could not read the service state");

                ServiceState::Unknown
            }
        }
    }

    pub async fn run(&self, name: &str, action: PowerAction) -> Result<(), ServiceError> {
        let verb = action.verb();
        let result = Process::new(self.command(verb, name))
            .timeout(2.minutes())
            .run()
            .await
            .map_err(|error| ServiceError(format!("The {verb} command for {name} could not run: {error}")))?;

        if result.successful() {
            return Ok(());
        }

        Err(ServiceError(failure(
            &result.error_output(),
            format!("The {verb} command for {name} failed."),
        )))
    }

    pub async fn logs(&self, name: &str) -> Result<String, ServiceError> {
        let result = Process::new(self.command("logs", name))
            .timeout(10.seconds())
            .run()
            .await
            .map_err(|error| ServiceError(format!("The log of {name} could not be read: {error}")))?;

        if !result.successful() {
            return Err(ServiceError(failure(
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

fn failure(error_output: &str, fallback: String) -> String {
    let output = error_output.trim();
    if output.is_empty() { fallback } else { output.to_owned() }
}

fn parse_services(list: &str, keep_running: &[&str]) -> Vec<Service> {
    list.split(',')
        .filter_map(|pair| {
            let (name, label) = pair.split_once('=')?;
            let (name, label) = (name.trim(), label.trim());
            let valid = !name.is_empty()
                && !label.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
                && !name.starts_with(['.', '-']);

            valid.then(|| Service {
                name: name.to_owned(),
                label: label.to_owned(),
                can_stop: !keep_running.contains(&name),
            })
        })
        .collect()
}
