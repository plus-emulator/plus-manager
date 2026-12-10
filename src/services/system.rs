use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::config::emulator::EmulatorConfig;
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

/// Controls the emulator's systemd unit through `laravel::process`, so tests fake it with `process::fake()`.
pub struct ServiceManager {
    config: EmulatorConfig,
}

#[singleton]
async fn service_manager(config: Section<EmulatorConfig>) -> laravel::Result<ServiceManager> {
    Ok(ServiceManager::new(EmulatorConfig::clone(&config)))
}

impl ServiceManager {
    pub fn new(config: EmulatorConfig) -> Self {
        Self { config }
    }

    pub fn unit(&self) -> &str {
        &self.config.service
    }

    /// `systemctl is-active` exits with 3 for a stopped unit, so the exit code is not checked.
    pub async fn state(&self) -> ServiceState {
        let result = Process::new(["systemctl", "is-active", self.unit()])
            .timeout(5.seconds())
            .run()
            .await;

        match result {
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
        let result = Process::new(["systemctl", action.verb(), self.unit()])
            .timeout(2.minutes())
            .run()
            .await
            .map_err(|error| ServiceError(format!("systemctl could not run: {error}")))?;

        if result.successful() {
            return Ok(());
        }

        let output = result.error_output();
        let output = output.trim();
        Err(ServiceError(if output.is_empty() {
            format!("systemctl {} failed.", action.verb())
        } else {
            output.to_owned()
        }))
    }
}
