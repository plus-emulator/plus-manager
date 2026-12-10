use laravel::config::Section;
use laravel::container::singleton;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PowerAction {
    Start,
    Stop,
    Restart,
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

    pub async fn state(&self) -> ServiceState {
        ServiceState::Unknown
    }

    pub async fn run(&self, action: PowerAction) -> Result<(), ServiceError> {
        Err(ServiceError(format!("{action:?} is not implemented yet")))
    }
}
