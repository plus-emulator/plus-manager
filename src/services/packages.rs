use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::UploadedFile;
use laravel::task;
use laravel::validation::InvalidInput;
use tokio::sync::{Mutex, MutexGuard};

use crate::config::server::PackagesConfig;
use crate::services::rcon::{Plugin, PluginId, Rcon, RconError};

mod archive;
pub(super) mod disk;
mod inventory;
mod ui_config;

use archive::{Limits, Policy, UnpackError};
use disk::Staging;
use inventory::{Folder, folders, list_client_plugins, list_themes};
use ui_config::UiConfig;

pub use archive::THEME_HAS_CODE;
pub use inventory::{ClientPlugin, ClientPlugins, Theme, Themes};
pub use ui_config::UNREADABLE;

const MB: u64 = 1024 * 1024;
const KEEP_BACKUPS: usize = 5;
const RESERVED_IDS: [&str; 5] = ["plus", "admin", "core", "volt", "system"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Theme,
    ClientPlugin,
    ServerPlugin,
}

impl Kind {
    pub fn manifest(self) -> Option<&'static str> {
        match self {
            Self::Theme => Some("theme.json"),
            Self::ClientPlugin => Some("plugin.json"),
            Self::ServerPlugin => None,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::ClientPlugin => "client plugin",
            Self::ServerPlugin => "server plugin",
        }
    }

    fn id_rule(self) -> &'static str {
        match self {
            Self::Theme => {
                "A theme id has at most 24 lowercase letters, digits and single dashes, and starts with a letter."
            }
            Self::ClientPlugin | Self::ServerPlugin => {
                "A plugin id has 3 to 24 lowercase letters and digits, and starts with a letter."
            }
        }
    }

    fn backup_folder(self) -> &'static str {
        match self {
            Self::Theme => "themes",
            Self::ClientPlugin => "client-plugins",
            Self::ServerPlugin => "server-plugins",
        }
    }

    fn not_configured(self) -> &'static str {
        match self {
            Self::Theme | Self::ClientPlugin => "No client folder is set. Set CLIENT_PATH in the panel settings first.",
            Self::ServerPlugin => {
                "No emulator plugins folder is set. Set EMULATOR_PLUGINS_PATH in the panel settings first."
            }
        }
    }

    fn is_reserved(id: &str) -> bool {
        RESERVED_IDS.contains(&id)
    }

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageId(String);

impl PackageId {
    pub fn parse(kind: Kind, id: &str) -> Option<Self> {
        let shape = match kind {
            Kind::Theme => is_theme_id(id),
            Kind::ClientPlugin | Kind::ServerPlugin => PluginId::parse(id).is_some(),
        };

        (shape && !Kind::is_reserved(id)).then(|| Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn plugin_id(&self) -> Option<PluginId> {
        PluginId::parse(&self.0)
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_theme_id(id: &str) -> bool {
    id.len() <= 24
        && id.bytes().next().is_some_and(|first| first.is_ascii_lowercase())
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error("This package does not exist.")]
    NotFound,
    #[error("{0}")]
    NotConfigured(&'static str),
    #[error("{0}")]
    Refused(String),
    #[error("{}", .0.iter().map(|(_, message)| message.as_str()).collect::<Vec<_>>().join(" "))]
    Invalid(Vec<(&'static str, String)>),
    #[error("{}", UiConfig::problem(.0))]
    Unreadable(String),
    #[error(
        "The emulator did not answer, so the plugin is not deleted: a running plugin may still use its files. \
         Start the emulator and try again."
    )]
    EmulatorSilent,
    #[error("{0}")]
    Io(String),
}

impl PackageError {
    pub fn invalid(self, field: &'static str) -> InvalidInput {
        let mut errors = InvalidInput::new();
        match self {
            Self::Invalid(messages) => {
                for (field, message) in messages {
                    errors.add(field, message);
                }
            }
            other => {
                errors.add(field, other.to_string());
            }
        }

        errors
    }
}

impl From<UnpackError> for PackageError {
    fn from(error: UnpackError) -> Self {
        match error {
            UnpackError::Refused(message) => Self::Refused(message),
            UnpackError::Io(error) => Self::Io(format!("The package could not be unpacked: {error}")),
        }
    }
}

fn io_error(what: &'static str) -> impl Fn(io::Error) -> PackageError {
    move |error| PackageError::Io(format!("{what}: {}", disk::explain(&error)))
}

#[derive(Debug)]
pub struct Outcome {
    pub target: String,
    pub status: String,
}

pub struct Packages {
    config: PackagesConfig,
    folder_locks: [Mutex<()>; 3],
    settings_lock: Mutex<()>,
}

#[singleton]
async fn packages(config: Section<PackagesConfig>) -> laravel::Result<Packages> {
    Ok(Packages::new(PackagesConfig::clone(&config)))
}

impl Packages {
    pub fn new(config: PackagesConfig) -> Self {
        Self {
            config,
            folder_locks: [Mutex::new(()), Mutex::new(()), Mutex::new(())],
            settings_lock: Mutex::new(()),
        }
    }

    pub fn config(&self) -> &PackagesConfig {
        &self.config
    }

    pub fn is_configured(&self, kind: Kind) -> bool {
        self.parent(kind).is_some()
    }

    pub async fn themes(&self) -> Themes {
        let (Some(parent), Some(settings)) = (self.parent(Kind::Theme), self.settings_path()) else {
            return Themes {
                standard: true,
                ..Themes::default()
            };
        };

        blocking(move || Ok(list_themes(&parent, &settings)))
            .await
            .unwrap_or_else(|error| Themes {
                configured: true,
                standard: true,
                settings_error: Some(error.to_string()),
                themes: Vec::new(),
            })
    }

    pub async fn client_plugins(&self) -> ClientPlugins {
        let (Some(parent), Some(settings)) = (self.parent(Kind::ClientPlugin), self.settings_path()) else {
            return ClientPlugins::default();
        };

        blocking(move || Ok(list_client_plugins(&parent, &settings)))
            .await
            .unwrap_or_else(|error| ClientPlugins {
                configured: true,
                settings_error: Some(error.to_string()),
                plugins: Vec::new(),
            })
    }

    pub async fn unlisted_server_plugins(&self, plugins: &[Plugin]) -> Vec<String> {
        let Some(parent) = self.parent(Kind::ServerPlugin) else {
            return Vec::new();
        };
        let listed: HashSet<String> = plugins.iter().filter_map(|plugin| plugin.id.clone()).collect();

        blocking(move || Ok(server_plugin_ids(&parent)))
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|id| !listed.contains(id))
            .collect()
    }

    pub async fn mark_installed(&self, plugins: &mut [Plugin]) {
        let Some(parent) = self.parent(Kind::ServerPlugin) else {
            return;
        };
        let ids: Vec<String> = plugins.iter().filter_map(|plugin| plugin.id.clone()).collect();
        let installed = blocking(move || {
            Ok(ids
                .into_iter()
                .filter(|id| {
                    PackageId::parse(Kind::ServerPlugin, id)
                        .is_some_and(|id| !server_plugin_files(&parent, &id).is_empty())
                })
                .collect::<HashSet<_>>())
        })
        .await
        .unwrap_or_default();

        for plugin in plugins {
            plugin.installed = plugin.id.as_ref().is_some_and(|id| installed.contains(id));
        }
    }

    pub async fn install_theme(
        &self,
        package: &UploadedFile,
        replace: bool,
        allow_code: bool,
    ) -> Result<Outcome, PackageError> {
        let installed = self.install(Kind::Theme, package, replace, allow_code).await?;
        let status = if installed.replaced {
            format!("{} is updated.", installed.title())
        } else {
            format!(
                "{} is uploaded. To offer it to players, tick it under 'Players can pick' and save.",
                installed.title()
            )
        };

        Ok(Outcome {
            target: installed.target(),
            status,
        })
    }

    pub async fn install_client_plugin(&self, package: &UploadedFile, replace: bool) -> Result<Outcome, PackageError> {
        let installed = self.install(Kind::ClientPlugin, package, replace, true).await?;
        let status = if installed.replaced {
            format!("{} is updated. It stays on or off as before.", installed.title())
        } else {
            format!(
                "{} is uploaded. It stays off until you switch it on.",
                installed.title()
            )
        };

        Ok(Outcome {
            target: installed.target(),
            status,
        })
    }

    pub async fn install_server_plugin(
        &self,
        rcon: &Rcon,
        package: &UploadedFile,
        replace: bool,
    ) -> Result<Outcome, PackageError> {
        let installed = self.install(Kind::ServerPlugin, package, replace, true).await?;
        let id = installed.id.to_string();
        let answer = match installed.id.plugin_id() {
            Some(plugin) => rcon.reload_plugin(&plugin).await,
            None => Err(RconError::NotAllowed(id.clone())),
        };
        let not_found = || {
            format!(
                "The files of '{id}' are uploaded, but the emulator did not load a plugin with this id. Check the \
                 reason in the plugin list, and that the file name is the plugin id."
            )
        };
        let status = match answer {
            Ok(lines) if lines.iter().any(|line| is_not_found_answer(&id, line)) => not_found(),
            Err(RconError::Rejected(reason)) if is_not_found_answer(&id, &reason) => not_found(),
            Ok(lines) if lines.is_empty() => format!("The plugin '{id}' is uploaded and loaded."),
            Ok(lines) => format!("The plugin '{id}' is uploaded. The emulator says: {}", lines.join(" ")),
            Err(RconError::Rejected(reason)) => {
                format!("The plugin '{id}' is uploaded, but the emulator could not load it: {reason}")
            }
            Err(_) => "The plugin is uploaded. The emulator did not answer, so it loads at the next start.".to_owned(),
        };

        Ok(Outcome { target: id, status })
    }

    pub async fn remove_theme(&self, id: &str) -> Result<Outcome, PackageError> {
        self.remove_client_package(Kind::Theme, id, UiConfig::forget_theme)
            .await
    }

    pub async fn remove_client_plugin(&self, id: &str) -> Result<Outcome, PackageError> {
        self.remove_client_package(Kind::ClientPlugin, id, |config, id| {
            config.set_plugin(id, false);
            Ok(())
        })
        .await
    }

    pub async fn remove_server_plugin(&self, rcon: &Rcon, id: &str) -> Result<Outcome, PackageError> {
        let id = PackageId::parse(Kind::ServerPlugin, id).ok_or(PackageError::NotFound)?;
        let plugin = id.plugin_id().ok_or(PackageError::NotFound)?;
        let parent = self.parent(Kind::ServerPlugin).ok_or(PackageError::NotFound)?;
        let backups = self.backups();
        let _folder = self.lock(Kind::ServerPlugin).await;

        let files = {
            let (parent, id) = (parent.clone(), id.clone());
            blocking(move || Ok(server_plugin_files(&parent, &id))).await?
        };
        if files.is_empty() {
            return Err(PackageError::NotFound);
        }
        match rcon.plugin_info(&plugin).await {
            Ok(_) | Err(RconError::Rejected(_)) => {}
            Err(_) => return Err(PackageError::EmulatorSilent),
        }

        {
            let id = id.clone();
            blocking(move || back_up(&backups, &parent, Kind::ServerPlugin, &id, &files)).await?;
        }

        let status = match rcon.reload_plugin(&plugin).await {
            Ok(_) => format!("The plugin '{id}' is removed and stopped. A copy is kept in the backups."),
            Err(RconError::Rejected(reason)) if is_not_found_answer(id.as_str(), &reason) => {
                format!("The plugin '{id}' is removed. A copy is kept in the backups.")
            }
            Err(_) => format!(
                "The files of '{id}' are removed. The plugin may still be running. Check the emulator before continuing."
            ),
        };

        Ok(Outcome {
            target: id.to_string(),
            status,
        })
    }

    pub async fn save_theme_settings(
        &self,
        active: Option<&str>,
        choices: &[String],
        standard: bool,
    ) -> Result<Outcome, PackageError> {
        let (Some(parent), Some(settings)) = (self.parent(Kind::Theme), self.settings_path()) else {
            return Err(PackageError::NotConfigured(Kind::Theme.not_configured()));
        };
        let active = active.unwrap_or_default().to_owned();
        let mut picked: Vec<String> = Vec::new();
        for choice in choices {
            if !picked.contains(choice) {
                picked.push(choice.clone());
            }
        }
        let backups = self.backups();
        let _folder = self.lock(Kind::Theme).await;
        let _settings = self.settings_lock.lock().await;

        blocking(move || {
            let usable: HashSet<String> = folders(&parent, Kind::Theme)
                .into_iter()
                .filter(|folder| folder.manifest.is_ok())
                .map(|folder| folder.id.0)
                .collect();
            let mut errors = Vec::new();
            if !active.is_empty() && !usable.contains(&active) {
                errors.push((
                    "active",
                    "Pick a theme that is installed and has no problem.".to_owned(),
                ));
            }
            if let Some(unknown) = picked.iter().find(|choice| !usable.contains(*choice)) {
                errors.push((
                    "choices",
                    format!("'{unknown}' is not an installed theme without a problem."),
                ));
            } else if !standard && picked.is_empty() {
                errors.push((
                    "choices",
                    "Pick at least one theme players can use when the standard look is off.".to_owned(),
                ));
            }
            if !errors.is_empty() {
                return Err(PackageError::Invalid(errors));
            }

            let mut config = UiConfig::read(&settings).map_err(PackageError::Unreadable)?;
            config.set_theme(&active, &picked, standard);
            if config.changed() {
                config
                    .save(&backups)
                    .map_err(io_error("The client settings file could not be saved"))?;
            }

            Ok(Outcome {
                target: if active.is_empty() {
                    "standard look".to_owned()
                } else {
                    active
                },
                status: "The theme settings are saved. Players see them when they load the hotel again.".to_owned(),
            })
        })
        .await
    }

    pub async fn switch_client_plugin(&self, id: &str, enabled: bool) -> Result<Outcome, PackageError> {
        let id = PackageId::parse(Kind::ClientPlugin, id).ok_or(PackageError::NotFound)?;
        let (Some(parent), Some(settings)) = (self.parent(Kind::ClientPlugin), self.settings_path()) else {
            return Err(PackageError::NotFound);
        };
        let backups = self.backups();
        let _folder = self.lock(Kind::ClientPlugin).await;
        let _settings = self.settings_lock.lock().await;

        blocking(move || {
            let folder = Folder::read(&parent, Kind::ClientPlugin, id).ok_or(PackageError::NotFound)?;
            if enabled && let Err(problem) = &folder.manifest {
                return Err(PackageError::Refused(format!(
                    "'{}' cannot be switched on: {problem}",
                    folder.id
                )));
            }

            let mut config = UiConfig::read(&settings).map_err(PackageError::Unreadable)?;
            config.set_plugin(folder.id.as_str(), enabled);
            if config.changed() {
                config
                    .save(&backups)
                    .map_err(io_error("The client settings file could not be saved"))?;
            }

            let state = if enabled { "on" } else { "off" };
            Ok(Outcome {
                target: folder.target(),
                status: format!(
                    "{} is switched {state}. Players get the change when they load the hotel again.",
                    folder.title()
                ),
            })
        })
        .await
    }

    async fn remove_client_package(
        &self,
        kind: Kind,
        id: &str,
        forget: fn(&mut UiConfig, &str) -> Result<(), PackageError>,
    ) -> Result<Outcome, PackageError> {
        let id = PackageId::parse(kind, id).ok_or(PackageError::NotFound)?;
        let (Some(parent), Some(settings)) = (self.parent(kind), self.settings_path()) else {
            return Err(PackageError::NotFound);
        };
        let backups = self.backups();
        let _folder = self.lock(kind).await;
        let _settings = self.settings_lock.lock().await;

        blocking(move || {
            let folder = Folder::read(&parent, kind, id).ok_or(PackageError::NotFound)?;
            let mut config = UiConfig::read(&settings).map_err(PackageError::Unreadable)?;
            forget(&mut config, folder.id.as_str())?;

            let files = std::slice::from_ref(&folder.path);
            let backup = move_to_backup(&backups, &parent, kind, &folder.id, files)?;
            if config.changed()
                && let Err(error) = config.save(&backups)
            {
                restore(&backup, files);
                return Err(io_error("The client settings file could not be saved")(error));
            }
            disk::prune_backups(&backups, kind.backup_folder(), folder.id.as_str(), KEEP_BACKUPS);

            Ok(Outcome {
                target: folder.target(),
                status: format!("{} is deleted. A copy is kept in the backups.", folder.title()),
            })
        })
        .await
    }

    async fn install(
        &self,
        kind: Kind,
        package: &UploadedFile,
        replace: bool,
        allow_code: bool,
    ) -> Result<Installed, PackageError> {
        let parent = self
            .parent(kind)
            .ok_or(PackageError::NotConfigured(kind.not_configured()))?;
        if package.size() > self.config.max_upload_mb.saturating_mul(MB) {
            return Err(PackageError::Refused(format!(
                "The package is larger than {} MB.",
                self.config.max_upload_mb
            )));
        }
        let upload = package.path().to_path_buf();
        let file_name = package.client_name().to_owned();
        let backups = self.backups();
        let limits = Limits {
            unpacked_bytes: self.config.max_unpacked_mb.saturating_mul(MB),
            file_bytes: self.config.max_file_mb.saturating_mul(MB),
        };
        let policy = Policy { kind, allow_code };
        let _folder = self.lock(kind).await;

        blocking(move || install_package(&parent, &backups, &upload, &file_name, replace, policy, limits)).await
    }

    async fn lock(&self, kind: Kind) -> MutexGuard<'_, ()> {
        self.folder_locks[kind.index()].lock().await
    }

    fn client_path(&self) -> Option<PathBuf> {
        present(self.config.client_path.as_deref())
    }

    fn parent(&self, kind: Kind) -> Option<PathBuf> {
        match kind {
            Kind::Theme => self.client_path().map(|client| client.join("themes")),
            Kind::ClientPlugin => self.client_path().map(|client| client.join("plugins")),
            Kind::ServerPlugin => present(self.config.emulator_plugins_path.as_deref()),
        }
    }

    fn settings_path(&self) -> Option<PathBuf> {
        present(self.config.client_ui_config.as_deref())
            .or_else(|| self.client_path().map(|client| client.join("ui-config.json")))
    }

    fn backups(&self) -> PathBuf {
        PathBuf::from(&self.config.backups)
    }
}

fn present(path: Option<&str>) -> Option<PathBuf> {
    path.map(str::trim).filter(|path| !path.is_empty()).map(PathBuf::from)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, PackageError> + Send + 'static,
) -> Result<T, PackageError> {
    task::spawn_blocking(work)
        .await
        .map_err(|error| PackageError::Io(format!("The file work stopped: {error}")))?
}

struct Installed {
    id: PackageId,
    name: Option<String>,
    version: Option<String>,
    replaced: bool,
}

impl Installed {
    fn target(&self) -> String {
        label(self.id.as_str(), self.version.as_deref())
    }

    fn title(&self) -> String {
        label(
            self.name.as_deref().unwrap_or(self.id.as_str()),
            self.version.as_deref(),
        )
    }
}

fn label(name: &str, version: Option<&str>) -> String {
    match version {
        Some(version) => format!("{name} {version}"),
        None => name.to_owned(),
    }
}

fn install_package(
    parent: &Path,
    backups: &Path,
    upload: &Path,
    file_name: &str,
    replace: bool,
    policy: Policy,
    limits: Limits,
) -> Result<Installed, PackageError> {
    let kind = policy.kind;
    if !parent.is_dir() {
        fs::create_dir(parent).map_err(io_error("The package folder could not be made"))?;
    }
    disk::remove_stale_staging(parent);

    let staging = Staging::create(parent).map_err(io_error("The staging folder could not be made"))?;
    let unpacked = archive::unpack(upload, file_name, policy, limits, staging.path())?;
    let id = unpacked.id;

    let old = existing_files(parent, kind, &id)?;
    if !old.is_empty() && !replace {
        return Err(PackageError::Refused(format!(
            "{} is already installed. Tick 'Replace' to update it.",
            installed_title(parent, kind, &id)
        )));
    }

    let backup = if old.is_empty() {
        None
    } else {
        Some(back_up(backups, parent, kind, &id, &old)?)
    };
    if let Err(error) = staging.publish(&parent.join(id.as_str())) {
        if let Some(backup) = &backup {
            restore(backup, &old);
        }
        return Err(PackageError::Io(format!(
            "The package could not be put in place: {error}"
        )));
    }

    Ok(Installed {
        id,
        name: unpacked.name,
        version: unpacked.version,
        replaced: backup.is_some(),
    })
}

fn existing_files(parent: &Path, kind: Kind, id: &PackageId) -> Result<Vec<PathBuf>, PackageError> {
    let mut names = vec![(id.to_string(), true)];
    if kind == Kind::ServerPlugin {
        names.push((format!("{id}.dll"), false));
    }

    let mut found = Vec::new();
    for (name, is_folder) in names {
        let path = parent.join(&name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if (is_folder && metadata.is_dir()) || (!is_folder && metadata.is_file()) => found.push(path),
            Ok(_) => {
                return Err(PackageError::Refused(format!(
                    "{name} in the {} folder is a link or another kind of file. Remove it by hand first.",
                    kind.noun()
                )));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error("The package folder could not be read")(error)),
        }
    }

    Ok(found)
}

fn installed_title(parent: &Path, kind: Kind, id: &PackageId) -> String {
    match Folder::read(parent, kind, id.clone()) {
        Some(folder) => folder.title(),
        None => id.to_string(),
    }
}

fn server_plugin_ids(parent: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(parent) else {
        return BTreeSet::new();
    };

    entries
        .take(disk::MAX_WALK_ENTRIES)
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let path = entry.path();
            let id = match name.strip_suffix(".dll") {
                Some(stem) if disk::is_real_file(&path) => stem.to_owned(),
                None if disk::is_real_dir(&path) => name,
                _ => return None,
            };

            PackageId::parse(Kind::ServerPlugin, &id).map(|id| id.0)
        })
        .collect()
}

fn is_not_found_answer(id: &str, answer: &str) -> bool {
    answer.contains(&format!("The plugin '{id}' was not found in the plugins folder."))
}

fn server_plugin_files(parent: &Path, id: &PackageId) -> Vec<PathBuf> {
    let folder = parent.join(id.as_str());
    let loose = parent.join(format!("{id}.dll"));

    [
        (folder, disk::is_real_dir as fn(&Path) -> bool),
        (loose, disk::is_real_file),
    ]
    .into_iter()
    .filter(|(path, is_kind)| is_kind(path))
    .map(|(path, _)| path)
    .collect()
}

fn back_up(
    backups: &Path,
    parent: &Path,
    kind: Kind,
    id: &PackageId,
    files: &[PathBuf],
) -> Result<PathBuf, PackageError> {
    let backup = move_to_backup(backups, parent, kind, id, files)?;
    disk::prune_backups(backups, kind.backup_folder(), id.as_str(), KEEP_BACKUPS);

    Ok(backup)
}

fn move_to_backup(
    backups: &Path,
    parent: &Path,
    kind: Kind,
    id: &PackageId,
    files: &[PathBuf],
) -> Result<PathBuf, PackageError> {
    let backup = disk::create_backup(backups, kind.backup_folder(), id.as_str())
        .map_err(io_error("The backup folder could not be made"))?;

    for (moved, file) in files.iter().enumerate() {
        let name = file.strip_prefix(parent).unwrap_or(file);
        if let Err(error) = disk::move_path(file, &backup.join(name)) {
            restore(&backup, &files[..moved]);
            return Err(PackageError::Io(format!(
                "{} could not be moved to the backups: {error}",
                name.display()
            )));
        }
    }

    Ok(backup)
}

fn restore(backup: &Path, files: &[PathBuf]) {
    for file in files {
        let Some(name) = file.file_name() else {
            continue;
        };
        if let Err(error) = disk::move_path(&backup.join(name), file) {
            tracing::error!(%error, file = %file.display(), backup = %backup.display(), "could not put a package back");
        }
    }
    let _ = fs::remove_dir(backup);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_ids_are_lowercase_words_joined_by_single_dashes() {
        for id in ["ocean", "deep-forest-2", "a", "a1-b2"] {
            assert!(PackageId::parse(Kind::Theme, id).is_some(), "{id}");
        }
        for id in [
            "",
            "Ocean",
            "-ocean",
            "ocean-",
            "oc--ean",
            "1ocean",
            "oc_ean",
            "admin",
            &"a".repeat(25),
        ] {
            assert!(PackageId::parse(Kind::Theme, id).is_none(), "{id}");
        }
    }

    #[test]
    fn plugin_ids_follow_the_emulator_rule_and_skip_reserved_ids() {
        assert!(PackageId::parse(Kind::ServerPlugin, "petshop").is_some());
        for id in ["ab", "pet-shop", "Petshop", "1petshop", "plus", "core", ".data"] {
            assert!(PackageId::parse(Kind::ServerPlugin, id).is_none(), "{id}");
            assert!(PackageId::parse(Kind::ClientPlugin, id).is_none(), "{id}");
        }
    }
}
