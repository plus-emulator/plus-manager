use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::config::emulator::EmulatorConfig;
use crate::config::server::ServicesConfig;
use crate::services::rcon::Rcon;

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
        let (service, rcon) = tokio::join!(service.state(), rcon.is_reachable());

        Self { service, rcon }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ServiceError(pub String);

/// Controls the emulator through `laravel::process`, so tests fake it with `process::fake()`.
/// A host without a systemd unit sets a control command that takes `status`, `start`, `stop` or `restart`.
pub struct ServiceManager {
    services: ServicesConfig,
    config: EmulatorConfig,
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
    pub fn new(services: ServicesConfig, config: EmulatorConfig) -> Self {
        Self { services, config }
    }

    fn control_command(&self) -> Option<Vec<&str>> {
        let command: Vec<&str> = self.services.control_command.as_deref()?.split_whitespace().collect();

        (!command.is_empty()).then_some(command)
    }

    fn command<'a>(&'a self, verb: &'a str) -> Vec<&'a str> {
        match self.control_command() {
            Some(mut command) => {
                command.push(verb);
                command
            }
            None => vec!["systemctl", verb, &self.config.service],
        }
    }

    /// A control command reports a running emulator with exit code 0.
    /// `systemctl is-active` exits with 3 for a stopped unit, so its output is read instead.
    pub async fn state(&self) -> ServiceState {
        let custom = self.control_command().is_some();
        let verb = if custom { "status" } else { "is-active" };
        let result = Process::new(self.command(verb)).timeout(5.seconds()).run().await;

        match result {
            Ok(result) if custom => {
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
                tracing::warn!(%error, "could not read the emulator service state");

                ServiceState::Unknown
            }
        }
    }

    pub async fn run(&self, action: PowerAction) -> Result<(), ServiceError> {
        let result = Process::new(self.command(action.verb()))
            .timeout(2.minutes())
            .run()
            .await
            .map_err(|error| ServiceError(format!("The emulator {} command could not run: {error}", action.verb())))?;

        if result.successful() {
            return Ok(());
        }

        let output = result.error_output();
        let output = output.trim();
        Err(ServiceError(if output.is_empty() {
            format!("The emulator {} command failed.", action.verb())
        } else {
            output.to_owned()
        }))
    }
}
