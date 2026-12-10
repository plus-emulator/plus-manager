use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use laravel::config::Section;
use laravel::container::singleton;
use serde::Serialize;
use tokio::io::AsyncWriteExt;

use crate::config::server::AssetsConfig;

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

/// Serves the asset folders from the settings. Every path from a request is checked to stay inside its folder,
/// after symbolic links are followed.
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
        let roots = config
            .roots
            .split(',')
            .filter_map(|pair| {
                let (label, path) = pair.split_once('=')?;
                let (label, path) = (label.trim(), path.trim());
                let key = slug(label);
                (!key.is_empty() && Path::new(path).is_absolute()).then(|| AssetRoot {
                    key,
                    label: label.to_owned(),
                    path: PathBuf::from(path),
                })
            })
            .collect();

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
        let dir = resolve(root, path)?;
        if !dir.is_dir() {
            return Err(AssetError::NotFound);
        }
        let prefix = clean(path).ok_or(AssetError::NotFound)?;
        let search = search.map(str::to_lowercase).filter(|search| !search.is_empty());

        let page = page.max(1);
        let (total, data) = tokio::task::spawn_blocking(move || read_page(&dir, &prefix, search.as_deref(), page))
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
        let file = resolve(root, path)?;
        if !file.is_file() {
            return Err(AssetError::NotFound);
        }

        Ok(file)
    }

    pub fn folder(&self, root: &AssetRoot, path: &str) -> Result<PathBuf, AssetError> {
        let dir = resolve(root, path)?;
        if !dir.is_dir() {
            return Err(AssetError::NotFound);
        }

        Ok(dir)
    }

    /// Copies an upload into the folder through a temporary name, so a half-written file never shows.
    pub async fn store(&self, folder: &Path, name: &str, source: &Path) -> Result<(), AssetError> {
        let target = folder.join(name);
        let partial = folder.join(format!(".{name}.upload"));
        let failed = |error: io::Error| AssetError::Io(format!("{name} could not be saved: {error}"));

        if let Err(error) = copy_new(source, &partial).await {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(failed(error));
        }
        if let Err(error) = tokio::fs::rename(&partial, &target).await {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(failed(error));
        }

        Ok(())
    }

    pub async fn delete(&self, root: &AssetRoot, path: &str) -> Result<(), AssetError> {
        let file = self.file(root, path)?;

        tokio::fs::remove_file(&file)
            .await
            .map_err(|error| AssetError::Io(format!("The file could not be deleted: {error}")))
    }
}

/// A plain file name with an extension the hotel uses. No folders, no hidden files.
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

/// Normalizes a request path to `a/b`, or `None` when it leaves the folder, is absolute or names a hidden file.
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

fn resolve(root: &AssetRoot, path: &str) -> Result<PathBuf, AssetError> {
    let relative = clean(path).ok_or(AssetError::NotFound)?;
    let base = root.path.canonicalize().map_err(|_| AssetError::NotFound)?;
    let target = base.join(&relative).canonicalize().map_err(|_| AssetError::NotFound)?;

    if target.starts_with(&base) {
        Ok(target)
    } else {
        Err(AssetError::NotFound)
    }
}

/// Writes into a new file, so a leftover partial that is a link cannot send the bytes elsewhere.
async fn copy_new(source: &Path, partial: &Path) -> io::Result<()> {
    match tokio::fs::remove_file(partial).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(partial)
        .await?;
    tokio::io::copy(&mut tokio::fs::File::open(source).await?, &mut file).await?;

    file.flush().await
}

/// Sorts the names first and reads the size and time only for the entries of `page`.
fn read_page(dir: &Path, prefix: &str, search: Option<&str>, page: usize) -> io::Result<(usize, Vec<Entry>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') || search.is_some_and(|search| !name.to_lowercase().contains(search)) {
            continue;
        }
        let Some(folder) = is_folder(&entry) else {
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
        .map(|(name, folder)| entry(dir, prefix, name, folder))
        .collect();

    Ok((total, entries))
}

/// Follows a link to see what it points to. `None` for a broken link.
fn is_folder(entry: &fs::DirEntry) -> Option<bool> {
    let kind = entry.file_type().ok()?;
    if kind.is_symlink() {
        return fs::metadata(entry.path()).ok().map(|metadata| metadata.is_dir());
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
