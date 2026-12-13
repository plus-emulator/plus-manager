use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::config::server::MaintenanceConfig;
use crate::models::AuditAction;
use crate::support::permissions::Permission;

const HELPER: [&str; 3] = ["/usr/bin/sudo", "-n", "/usr/local/sbin/plus-manager-maintenance"];

#[derive(Clone, Copy, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Check,
    Update,
    Rollback,
    Backup,
    Restore,
    Assets,
}

impl Action {
    pub fn permission(self) -> Permission {
        match self {
            Self::Check | Self::Update | Self::Rollback => Permission::UpdatesManage,
            Self::Backup => Permission::BackupsCreate,
            Self::Restore | Self::Assets => Permission::BackupsRestore,
        }
    }

    pub fn audit(self) -> AuditAction {
        match self {
            Self::Check => AuditAction::MaintenanceCheck,
            Self::Update => AuditAction::MaintenanceUpdate,
            Self::Rollback => AuditAction::MaintenanceRollback,
            Self::Backup => AuditAction::MaintenanceBackup,
            Self::Restore => AuditAction::MaintenanceRestore,
            Self::Assets => AuditAction::MaintenanceAssets,
        }
    }

    pub fn confirmation(self) -> Option<&'static str> {
        match self {
            Self::Check | Self::Backup => None,
            Self::Update => Some("UPDATE"),
            Self::Rollback => Some("ROLLBACK"),
            Self::Restore | Self::Assets => Some("RESTORE"),
        }
    }

    pub fn accepts(self, target: Option<&str>) -> bool {
        match self {
            Self::Check | Self::Update | Self::Backup => target.is_none(),
            Self::Rollback | Self::Restore | Self::Assets => target.is_some_and(is_backup_id),
        }
    }
}

fn is_backup_id(id: &str) -> bool {
    id.len() == 25
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 15 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Running,
    Succeeded,
    Failed,
    Interrupted,
    Available,
    Current,
}

#[derive(Serialize, Deserialize)]
struct Job {
    action: Action,
    state: State,
    started: u64,
}

#[derive(Serialize, Deserialize)]
struct Backup {
    id: String,
    bytes: u64,
    assets: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Status {
    backups: Vec<Backup>,
    rollback: Option<String>,
    last: Option<Job>,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("Turn on maintenance in the panel settings first.")]
    Disabled,
    #[error("Another job is running. Wait for it to finish.")]
    Busy,
    #[error("Could not confirm the job started. Refresh maintenance before trying again.")]
    Unconfirmed,
}

pub struct Maintenance {
    pub enabled: bool,
}

#[singleton]
async fn maintenance(config: Section<MaintenanceConfig>) -> laravel::Result<Maintenance> {
    Ok(Maintenance::new(config.enabled))
}

impl Maintenance {
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    pub async fn status(&self) -> Option<Status> {
        if !self.enabled {
            return None;
        }
        let output = Process::new([&HELPER[..], &["status"]].concat())
            .timeout(5.seconds())
            .run()
            .await
            .ok()?;
        if !output.successful() {
            return None;
        }
        let status: Status = serde_json::from_str(&output.output()).ok()?;
        if status.rollback.as_deref().is_some_and(|id| !is_backup_id(id))
            || status.backups.iter().any(|entry| !is_backup_id(&entry.id))
        {
            return None;
        }
        Some(status)
    }

    pub async fn start(&self, action: Action, target: Option<&str>) -> Result<(), StartError> {
        if !self.enabled {
            return Err(StartError::Disabled);
        }
        let verb = match action {
            Action::Check => "check",
            Action::Update => "update",
            Action::Rollback => "rollback",
            Action::Backup => "backup",
            Action::Restore => "restore",
            Action::Assets => "assets",
        };
        let mut command = HELPER.to_vec();
        command.extend(["start", verb]);
        command.extend(target);
        match Process::new(command).timeout(10.seconds()).run().await {
            Ok(output) if output.successful() => Ok(()),
            Ok(output) if output.exit_code() == Some(75) => Err(StartError::Busy),
            _ => Err(StartError::Unconfirmed),
        }
    }
}
