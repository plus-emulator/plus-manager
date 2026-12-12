use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::archive::{self, Manifest};
use super::{Kind, PackageId, UiConfig, disk, label};

#[derive(Debug, Serialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub authors: Vec<String>,
    pub size: u64,
    pub has_code: bool,
    pub changed: u64,
    pub active: bool,
    pub choice: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Default)]
pub struct Themes {
    pub configured: bool,
    pub standard: bool,
    pub settings_error: Option<String>,
    pub themes: Vec<Theme>,
}

#[derive(Debug, Serialize)]
pub struct ClientPlugin {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub authors: Vec<String>,
    pub api: Option<String>,
    pub size: u64,
    pub changed: u64,
    pub enabled: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Default)]
pub struct ClientPlugins {
    pub configured: bool,
    pub settings_error: Option<String>,
    pub plugins: Vec<ClientPlugin>,
}

pub(super) struct Folder {
    pub(super) id: PackageId,
    pub(super) path: PathBuf,
    pub(super) manifest: Result<Manifest, String>,
}

impl Folder {
    pub(super) fn read(parent: &Path, kind: Kind, id: PackageId) -> Option<Self> {
        let path = parent.join(id.as_str());
        if !disk::is_real_dir(&path) {
            return None;
        }
        let manifest = read_manifest(&path, kind, &id);

        Some(Self { id, path, manifest })
    }

    pub(super) fn target(&self) -> String {
        label(
            self.id.as_str(),
            self.manifest
                .as_ref()
                .ok()
                .and_then(|manifest| manifest.version.as_deref()),
        )
    }

    pub(super) fn title(&self) -> String {
        match &self.manifest {
            Ok(manifest) => label(
                manifest.name.as_deref().unwrap_or(self.id.as_str()),
                manifest.version.as_deref(),
            ),
            Err(_) => self.id.to_string(),
        }
    }
}

pub(super) fn folders(parent: &Path, kind: Kind) -> Vec<Folder> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut found: Vec<Folder> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Folder::read(parent, kind, PackageId::parse(kind, &name)?)
        })
        .collect();
    found.sort_by(|a, b| a.id.0.cmp(&b.id.0));

    found
}

fn read_manifest(folder: &Path, kind: Kind, id: &PackageId) -> Result<Manifest, String> {
    let name = kind.manifest().unwrap_or_default();
    let path = folder.join(name);
    let metadata = fs::symlink_metadata(&path).map_err(|_| format!("{name} is missing."))?;
    if !metadata.is_file() {
        return Err(format!("{name} is not a plain file."));
    }
    if metadata.len() > archive::MAX_MANIFEST_BYTES {
        return Err(format!("{name} is larger than 1 MB."));
    }

    let bytes = fs::read(&path).map_err(|error| format!("{name} could not be read: {error}"))?;
    let manifest = Manifest::parse(kind, &bytes)?;
    if &manifest.id != id {
        return Err(format!(
            "The id in {name} is '{}', not the folder name '{id}'.",
            manifest.id
        ));
    }

    Ok(manifest)
}

pub(super) fn list_themes(parent: &Path, settings: &Path) -> Themes {
    let (active, choices, standard, settings_error) = match UiConfig::read(settings) {
        Ok(config) => (
            config.theme_active(),
            config.theme_choices(),
            config.theme_standard(),
            None,
        ),
        Err(reason) => (String::new(), Vec::new(), true, Some(UiConfig::problem(&reason))),
    };

    let themes = folders(parent, Kind::Theme)
        .into_iter()
        .map(|folder| {
            let walk = disk::walk(&folder.path);
            let has_code_files = walk
                .extensions
                .iter()
                .any(|extension| archive::THEME_CODE_FILES.contains(&extension.as_str()));
            let id = folder.id.to_string();
            let changed = disk::modified_seconds(&folder.path);
            let (name, version, authors, has_entry, problem) = match folder.manifest {
                Ok(manifest) => (
                    manifest.name.unwrap_or_else(|| id.clone()),
                    manifest.version,
                    manifest.authors,
                    manifest.entry.is_some(),
                    None,
                ),
                Err(problem) => (id.clone(), None, Vec::new(), false, Some(problem)),
            };

            Theme {
                active: active == id,
                choice: choices.contains(&id),
                id,
                name,
                version,
                authors,
                size: walk.size,
                has_code: has_entry || has_code_files,
                changed,
                problem,
            }
        })
        .collect();

    Themes {
        configured: true,
        standard,
        settings_error,
        themes,
    }
}

pub(super) fn list_client_plugins(parent: &Path, settings: &Path) -> ClientPlugins {
    let (enabled, settings_error) = match UiConfig::read(settings) {
        Ok(config) => (config.enabled_plugins(), None),
        Err(reason) => (Vec::new(), Some(UiConfig::problem(&reason))),
    };

    let plugins = folders(parent, Kind::ClientPlugin)
        .into_iter()
        .map(|folder| {
            let size = disk::walk(&folder.path).size;
            let changed = disk::modified_seconds(&folder.path);
            let id = folder.id.to_string();
            let (name, version, authors, api, problem) = match folder.manifest {
                Ok(manifest) => (
                    manifest.name.unwrap_or_else(|| id.clone()),
                    manifest.version,
                    manifest.authors,
                    Some(manifest.api),
                    None,
                ),
                Err(problem) => (id.clone(), None, Vec::new(), None, Some(problem)),
            };

            ClientPlugin {
                enabled: enabled.contains(&id),
                id,
                name,
                version,
                authors,
                api,
                size,
                changed,
                problem,
            }
        })
        .collect();

    ClientPlugins {
        configured: true,
        settings_error,
        plugins,
    }
}
