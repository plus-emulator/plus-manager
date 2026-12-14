use std::cmp::Reverse;

use laravel::Enum;
use laravel::process::Process;
use laravel::time::{Dates, Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use crate::config::server::R2Config;

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("Unknown backup.")]
    Invalid,
    #[error("You can delete a backup seven days after upload.")]
    Protected,
    #[error("Could not confirm the operation. Check your R2 connection and refresh the list.")]
    Unavailable,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Object {
    path: String,
    size: u64,
    mod_time: Timestamp,
    is_dir: bool,
}

impl Object {
    fn protected(&self) -> bool {
        self.mod_time.as_second() <= 0 || self.mod_time > laravel::now().minus(168.hours()).timestamp()
    }

    fn backup(&self) -> Option<Backup> {
        let id = self.path.strip_suffix(".tar")?;
        if self.is_dir || !is_archive_id(id) {
            return None;
        }
        Some(Backup {
            id: id.to_owned(),
            bytes: self.size,
            uploaded: self.mod_time.as_second(),
            protected: self.protected(),
            legacy: false,
        })
    }
}

#[derive(Serialize)]
pub struct Backup {
    id: String,
    bytes: u64,
    uploaded: i64,
    protected: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    legacy: bool,
}

pub(super) fn is_backup_id(id: &str) -> bool {
    matches!(id.len(), 19 | 25)
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 15 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Parts {
    Database,
    Assets,
    All,
}

impl Parts {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Database => "database",
            Self::Assets => "assets",
            Self::All => "all",
        }
    }
}

pub fn restorable_parts(archive: &str) -> Option<&'static [Parts]> {
    let (stamp, parts): (_, &[Parts]) = match archive.rsplit_once('-') {
        Some((stamp, "database")) => (stamp, &[Parts::Database]),
        Some((stamp, "files")) => (stamp, &[Parts::Assets]),
        _ => (archive, &[Parts::Database, Parts::Assets, Parts::All]),
    };
    (stamp.len() == 25 && is_backup_id(stamp)).then_some(parts)
}

fn is_archive_id(id: &str) -> bool {
    match id.rsplit_once('-') {
        Some((stamp, "files" | "database")) => stamp.len() == 25 && is_backup_id(stamp),
        _ => is_backup_id(id),
    }
}

fn nightly_backups(objects: &[Object]) -> Vec<Backup> {
    let mut groups = BTreeMap::new();
    for file in objects {
        let Some((id, name)) = file.path.split_once('/') else {
            continue;
        };
        if file.is_dir || file.size == 0 || id.len() != 15 || !is_backup_id(&format!("{id}-000")) {
            continue;
        }
        if matches!(name, "database.sql.gz" | "hotel.tar.gz" | "settings.tar.gz") {
            groups.entry(id).or_insert_with(BTreeMap::new).insert(name, file);
        }
    }
    groups
        .into_iter()
        .filter(|(_, files)| files.len() == 3)
        .map(|(id, files)| Backup {
            id: id.to_owned(),
            bytes: files.values().map(|file| file.size).sum(),
            uploaded: files
                .values()
                .map(|file| file.mod_time.as_second())
                .max()
                .unwrap_or_default(),
            protected: files.values().any(|file| file.protected()),
            legacy: true,
        })
        .collect()
}

pub struct Backups {
    config: String,
    rclone: String,
    pub bucket: Option<String>,
    pub nightly: bool,
}

impl Backups {
    pub fn new(settings: &R2Config) -> Self {
        let mut config = settings.config.trim().to_owned();
        let mut rclone = settings.rclone.clone();
        let mut bucket = settings.bucket.trim().to_owned();
        if config.is_empty() && bucket.is_empty() && Path::new(".plusemu-installer").is_file() {
            let (file, exe) = if cfg!(windows) {
                ("r2.conf", r".\rclone.exe")
            } else {
                (
                    "/usr/local/lib/plusemu/manager-r2.conf",
                    "/usr/local/lib/plusemu/rclone",
                )
            };
            config = file.to_owned();
            rclone = exe.to_owned();
            if let Ok(contents) = std::fs::read_to_string(file)
                && let Some(name) = contents
                    .lines()
                    .next()
                    .and_then(|line| line.strip_prefix("# bucket = "))
            {
                bucket = name.to_owned();
            }
        }
        let valid = !config.is_empty()
            && (3..=63).contains(&bucket.len())
            && !bucket.starts_with('-')
            && !bucket.ends_with('-')
            && bucket
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        Self {
            config,
            rclone,
            bucket: valid.then_some(bucket),
            nightly: settings.nightly,
        }
    }

    pub async fn list(&self) -> Result<Vec<Backup>, BackupError> {
        let bucket = self.bucket.as_deref().ok_or(BackupError::Unavailable)?;
        let (mut backups, nightly) = tokio::try_join!(self.archives(bucket), self.legacy_archives(bucket))?;
        backups.extend(nightly);
        backups.sort_by_key(|backup| Reverse(backup.uploaded));
        Ok(backups)
    }

    async fn archives(&self, bucket: &str) -> Result<Vec<Backup>, BackupError> {
        let json = self
            .run(&[
                "lsjson",
                "--use-server-modtime",
                "--files-only",
                &format!("r2:{bucket}/plusemu"),
            ])
            .await?;
        let objects: Vec<Object> = serde_json::from_str(&json).map_err(|_| BackupError::Unavailable)?;
        Ok(objects.iter().filter_map(Object::backup).collect())
    }

    async fn legacy_archives(&self, bucket: &str) -> Result<Vec<Backup>, BackupError> {
        if !self.nightly {
            return Ok(Vec::new());
        }
        let json = self
            .run(&[
                "lsjson",
                "--use-server-modtime",
                "--files-only",
                "--recursive",
                &format!("r2:{bucket}/nightly"),
            ])
            .await?;
        let files: Vec<Object> = serde_json::from_str(&json).map_err(|_| BackupError::Unavailable)?;
        Ok(nightly_backups(&files))
    }

    pub async fn delete(&self, id: &str) -> Result<(), BackupError> {
        if !is_archive_id(id) {
            return Err(BackupError::Invalid);
        }
        let bucket = self.bucket.as_deref().ok_or(BackupError::Unavailable)?;
        let file = format!("{id}.tar");
        let target = format!("r2:{bucket}/plusemu/{file}");
        let json = self.run(&["lsjson", "--use-server-modtime", "--stat", &target]).await?;
        let object: Object = serde_json::from_str(&json).map_err(|_| BackupError::Unavailable)?;
        if object.is_dir || object.path != file {
            return Err(BackupError::Unavailable);
        }
        if object.protected() {
            return Err(BackupError::Protected);
        }
        self.run(&["deletefile", &target]).await?;
        Ok(())
    }

    async fn run(&self, args: &[&str]) -> Result<String, BackupError> {
        let command = [&[self.rclone.as_str(), "--config", &self.config][..], args].concat();
        let result = Process::new(command)
            .timeout(30.seconds())
            .run()
            .await
            .map_err(|_| BackupError::Unavailable)?;
        if !result.successful() {
            return Err(BackupError::Unavailable);
        }
        Ok(result.output().into_owned())
    }
}
