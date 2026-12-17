use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::config::server::{MaintenanceConfig, SystemHelperConfig};
use crate::models::AuditAction;
use crate::services::backups::Parts;
use crate::services::system_helper::{HelperClient, Request};
use crate::support::permissions::Permission;

const HELPER: [&str; 3] = ["/usr/bin/sudo", "-n", "/usr/local/sbin/plus-manager-maintenance"];

#[derive(Clone, Copy, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Check,
    Update,
    Backup,
    Restore,
    Assets,
    Recover,
}

impl Action {
    pub fn permission(self) -> Permission {
        match self {
            Self::Check | Self::Update => Permission::UpdatesManage,
            Self::Backup => Permission::BackupsCreate,
            Self::Restore | Self::Assets | Self::Recover => Permission::BackupsRestore,
        }
    }

    pub fn audit(self) -> AuditAction {
        match self {
            Self::Check => AuditAction::MaintenanceCheck,
            Self::Update => AuditAction::MaintenanceUpdate,
            Self::Backup => AuditAction::MaintenanceBackup,
            Self::Restore => AuditAction::MaintenanceRestore,
            Self::Assets => AuditAction::MaintenanceAssets,
            Self::Recover => AuditAction::BackupRestore,
        }
    }

    pub fn confirmation(self) -> Option<&'static str> {
        match self {
            Self::Check | Self::Backup => None,
            Self::Update => Some("UPDATE"),
            Self::Restore | Self::Assets | Self::Recover => Some("RESTORE"),
        }
    }

    pub fn accepts(self, target: Option<&str>) -> bool {
        match self {
            Self::Check | Self::Update => target.is_none(),
            Self::Backup => matches!(target, None | Some("database" | "files")),
            Self::Restore | Self::Assets => target.is_some_and(is_backup_id),
            Self::Recover => false,
        }
    }
}

fn is_backup_id(id: &str) -> bool {
    id.len() == 25 && super::backups::is_backup_id(id)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Running,
    Succeeded,
    Failed,
    UploadFailed,
    Interrupted,
    Missing,
    Available,
    Current,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    All,
    Database,
    Files,
}

#[derive(Serialize, Deserialize)]
struct Job {
    action: Action,
    state: State,
    started: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parts: Option<Parts>,
}

#[derive(Serialize, Deserialize)]
struct Backup {
    id: String,
    bytes: u64,
    assets: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
}

#[derive(Serialize, Deserialize)]
pub struct Status {
    #[serde(skip_serializing_if = "Option::is_none")]
    actions: Option<Vec<Action>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retention: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selective: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    r2: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recover: Option<bool>,
    #[serde(default, skip_serializing)]
    bucket: Option<String>,
    backups: Vec<Backup>,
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
    #[error("This server cannot restore this R2 bucket from the panel.")]
    Unavailable,
    #[error("Restore backups on the server with plusemu-update -Rollback.")]
    WindowsRestore,
}

pub struct Maintenance {
    pub enabled: bool,
    helper: Option<HelperClient>,
}

#[singleton]
async fn maintenance(
    config: Section<MaintenanceConfig>,
    helper: Section<SystemHelperConfig>,
) -> laravel::Result<Maintenance> {
    Ok(match helper.client() {
        Some(helper) if config.enabled => Maintenance::with_helper(helper),
        _ => Maintenance::new(config.enabled),
    })
}

impl Maintenance {
    pub fn new(enabled: bool) -> Self {
        Self { enabled, helper: None }
    }

    pub fn with_helper(helper: HelperClient) -> Self {
        Self {
            enabled: true,
            helper: Some(helper),
        }
    }

    pub async fn status(&self) -> Option<Status> {
        if !self.enabled {
            return None;
        }
        if let Some(helper) = &self.helper {
            let status: Status = helper.send(&Request::MaintenanceStatus).await.ok()?;
            return status
                .backups
                .iter()
                .all(|entry| super::backups::is_backup_id(&entry.id))
                .then_some(status);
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
        if status.backups.iter().any(|entry| !is_backup_id(&entry.id)) {
            return None;
        }
        Some(status)
    }

    pub async fn recovers(&self, bucket: Option<&str>) -> bool {
        let Some(bucket) = bucket else {
            return false;
        };
        self.status()
            .await
            .is_some_and(|status| status.recover == Some(true) && status.bucket.as_deref() == Some(bucket))
    }

    pub async fn recover(&self, archive: &str, parts: Parts, bucket: Option<&str>) -> Result<(), StartError> {
        if !self.enabled {
            return Err(StartError::Disabled);
        }
        if !self.recovers(bucket).await {
            return Err(StartError::Unavailable);
        }
        self.start(Action::Recover, &[archive, parts.as_str()]).await
    }

    pub async fn start(&self, action: Action, arguments: &[&str]) -> Result<(), StartError> {
        if !self.enabled {
            return Err(StartError::Disabled);
        }
        if let Some(helper) = &self.helper {
            return self.start_on_windows(helper, action).await;
        }
        let verb = match action {
            Action::Check => "check",
            Action::Update => "update",
            Action::Backup => "backup",
            Action::Restore => "restore",
            Action::Assets => "assets",
            Action::Recover => "recover",
        };
        let mut command = HELPER.to_vec();
        command.extend(["start", verb]);
        command.extend(arguments);
        match Process::new(command).timeout(10.seconds()).run().await {
            Ok(output) if output.successful() => Ok(()),
            Ok(output) if output.exit_code() == Some(75) => Err(StartError::Busy),
            _ => Err(StartError::Unconfirmed),
        }
    }

    async fn start_on_windows(&self, helper: &HelperClient, action: Action) -> Result<(), StartError> {
        if matches!(action, Action::Restore | Action::Assets | Action::Recover) {
            return Err(StartError::WindowsRestore);
        }
        if self
            .status()
            .await
            .and_then(|status| status.last)
            .is_some_and(|job| matches!(job.state, State::Running))
        {
            return Err(StartError::Busy);
        }
        helper
            .send::<serde_json::Value>(&Request::MaintenanceStart { action })
            .await
            .map(|_| ())
            .map_err(|_| StartError::Unconfirmed)
    }
}
