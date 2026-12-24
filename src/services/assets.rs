use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use laravel::config::Section;
use laravel::container::singleton;
use serde::Serialize;

use crate::config::server::AssetsConfig;
use crate::services::packages::disk;

pub const PER_PAGE: usize = 100;

const PREVIEW_EXTENSIONS: [&str; 5] = ["png", "gif", "jpg", "jpeg", "webp"];
const UPLOAD_EXTENSIONS: [&str; 13] = [
    "png", "gif", "jpg", "jpeg", "webp", "json", "nitro", "txt", "xml", "mp3", "ogg", "wav", "swf",
];

#[derive(Debug, Clone, Serialize)]
pub struct AssetRoot {
    pub key: String,
    pub label: String,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum GameFolder {
    Furniture { icons: Option<IconFolder> },
    Clothing,
}

#[derive(Serialize)]
pub struct IconFolder {
    root: String,
    path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    pub size: Option<u64>,
    pub modified: Option<u64>,
    pub preview: bool,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    pub data: Vec<Entry>,
    pub total: usize,
    pub page: usize,
    pub per_page: usize,
    pub last_page: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("This file or folder does not exist.")]
    NotFound,
    #[error("{0}")]
    Io(String),
}

pub struct Assets {
    roots: Vec<AssetRoot>,
    max_upload_mb: u64,
}

#[singleton]
async fn assets(config: Section<AssetsConfig>) -> laravel::Result<Assets> {
    Ok(Assets::new(AssetsConfig::clone(&config)))
}

impl Assets {
    pub fn new(config: AssetsConfig) -> Self {
        let roots = super::config_pairs("ASSET_ROOTS", &config.roots, |label, path| {
            let key = slug(label);
            (!key.is_empty() && Path::new(path).is_absolute()).then(|| AssetRoot {
                key,
                label: label.to_owned(),
                path: PathBuf::from(path),
            })
        });

        Self {
            roots,
            max_upload_mb: config.max_upload_mb,
        }
    }

    pub fn roots(&self) -> &[AssetRoot] {
        &self.roots
    }

    pub fn root(&self, key: &str) -> Option<&AssetRoot> {
        self.roots.iter().find(|root| root.key == key)
    }

    pub fn game_folder(&self, root: &AssetRoot, path: &str, hotel_files: Option<&str>) -> Option<GameFolder> {
        let hotel = Path::new(hotel_files?);
        let folder = root.path.join(path);
        if folder == hotel.join("assets/figure") {
            return Some(GameFolder::Clothing);
        }
        if folder != hotel.join("assets/furniture") {
            return None;
        }
        let directory = hotel.join("c_images/hof_furni/icons");
        let icons = self.roots.iter().find_map(|root| {
            let path = directory.strip_prefix(&root.path).ok()?;
            Some(IconFolder {
                root: root.key.clone(),
                path: clean(path.to_str()?)?,
            })
        });
        Some(GameFolder::Furniture { icons })
    }

    pub fn max_upload_mb(&self) -> u64 {
        self.max_upload_mb
    }

    pub async fn list(
        &self,
        root: &AssetRoot,
        path: &str,
        search: Option<&str>,
        page: usize,
    ) -> Result<Listing, AssetError> {
        let dir = resolve_folder(root, path)?;
        let search = search.map(str::to_lowercase).filter(|search| !search.is_empty());

        let page = page.max(1);
        let (total, data) = tokio::task::spawn_blocking(move || read_page(&dir, search.as_deref(), page))
            .await
            .map_err(|error| AssetError::Io(error.to_string()))?
            .map_err(|error| AssetError::Io(format!("The folder could not be read: {error}")))?;
        let last_page = total.div_ceil(PER_PAGE).max(1);

        Ok(Listing {
            data,
            total,
            page,
            per_page: PER_PAGE,
            last_page,
        })
    }

    pub fn file(&self, root: &AssetRoot, path: &str) -> Result<PathBuf, AssetError> {
        Ok(resolve_file(root, path)?.target)
    }

    pub fn folder(&self, root: &AssetRoot, path: &str) -> Result<PathBuf, AssetError> {
        Ok(resolve_folder(root, path)?.target)
    }

    pub async fn store(&self, folder: &Path, name: &str, source: &Path, overwrite: bool) -> Result<(), AssetError> {
        let target = folder.join(name);
        let source = source.to_owned();
        let folder = folder.to_owned();

        tokio::task::spawn_blocking(move || -> io::Result<()> {
            let mut builder = tempfile::Builder::new();
            #[cfg(unix)]
            builder.permissions(fs::Permissions::from_mode(0o644));
            let mut staged = builder.tempfile_in(folder)?;
            io::copy(&mut fs::File::open(source)?, staged.as_file_mut())?;
            if overwrite {
                staged.persist(target)?;
            } else {
                staged.persist_noclobber(target)?;
            }

            Ok(())
        })
        .await
        .map_err(|error| AssetError::Io(error.to_string()))?
        .map_err(|error| AssetError::Io(format!("{name} could not be saved: {}", disk::explain(&error))))
    }

    pub async fn delete(&self, root: &AssetRoot, path: &str) -> Result<(), AssetError> {
        let file = resolve_file(root, path)?;

        tokio::fs::remove_file(file.entry)
            .await
            .map_err(|error| AssetError::Io(format!("The file could not be deleted: {}", disk::explain(&error))))
    }
}

pub fn valid_upload_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };

    (1..=128).contains(&name.len())
        && !stem.is_empty()
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && UPLOAD_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
}

pub fn is_preview(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| PREVIEW_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

pub fn join_path(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

pub fn clean(path: &str) -> Option<String> {
    if path.contains(['\\', '\0']) {
        return None;
    }

    let mut parts = Vec::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str().filter(|part| !part.starts_with('.'))?),
            Component::CurDir => {}
            _ => return None,
        }
    }

    Some(parts.join("/"))
}

struct ResolvedAsset {
    base: PathBuf,
    relative: String,
    entry: PathBuf,
    target: PathBuf,
}

fn resolve_file(root: &AssetRoot, path: &str) -> Result<ResolvedAsset, AssetError> {
    let file = resolve(root, path)?;
    if !file.target.is_file() {
        return Err(AssetError::NotFound);
    }
    Ok(file)
}

fn resolve_folder(root: &AssetRoot, path: &str) -> Result<ResolvedAsset, AssetError> {
    let folder = resolve(root, path)?;
    if !folder.target.is_dir() {
        return Err(AssetError::NotFound);
    }
    Ok(folder)
}

fn resolve(root: &AssetRoot, path: &str) -> Result<ResolvedAsset, AssetError> {
    let relative = clean(path).ok_or(AssetError::NotFound)?;
    let base = root.path.canonicalize().map_err(|_| AssetError::NotFound)?;
    let mut entry = base.clone();
    let mut target = base.clone();
    for component in Path::new(&relative).components() {
        entry = target.join(component);
        target = visible_target(&base, &entry).ok_or(AssetError::NotFound)?;
    }

    Ok(ResolvedAsset {
        base,
        relative,
        entry,
        target,
    })
}

fn visible_target(base: &Path, entry: &Path) -> Option<PathBuf> {
    let target = entry.canonicalize().ok()?;
    let relative = target.strip_prefix(base).ok()?;
    clean(relative.to_str()?)?;

    Some(target)
}

fn read_page(dir: &ResolvedAsset, search: Option<&str>, page: usize) -> io::Result<(usize, Vec<Entry>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir.target)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') || search.is_some_and(|search| !name.to_lowercase().contains(search)) {
            continue;
        }
        let Some(folder) = is_folder(&dir.base, &entry) else {
            continue;
        };
        found.push((name, folder));
    }

    found.sort_by(|(a, a_folder), (b, b_folder)| {
        (!a_folder, a.to_lowercase(), a).cmp(&(!b_folder, b.to_lowercase(), b))
    });

    let total = found.len();
    let entries = found
        .into_iter()
        .skip((page - 1).saturating_mul(PER_PAGE))
        .take(PER_PAGE)
        .map(|(name, folder)| entry(&dir.target, &dir.relative, name, folder))
        .collect();

    Ok((total, entries))
}

fn is_folder(base: &Path, entry: &fs::DirEntry) -> Option<bool> {
    let kind = entry.file_type().ok()?;
    if kind.is_symlink() {
        return fs::metadata(visible_target(base, &entry.path())?)
            .ok()
            .map(|metadata| metadata.is_dir());
    }

    Some(kind.is_dir())
}

fn entry(dir: &Path, prefix: &str, name: String, folder: bool) -> Entry {
    let metadata = fs::metadata(dir.join(&name)).ok();

    Entry {
        path: join_path(prefix, &name),
        kind: if folder { "folder" } else { "file" },
        size: metadata.as_ref().filter(|_| !folder).map(fs::Metadata::len),
        modified: metadata
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs()),
        preview: !folder && is_preview(&name),
        name,
    }
}

fn slug(label: &str) -> String {
    let mut slug = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }

    slug.trim_end_matches('-').to_owned()
}
