//! Inspects an uploaded package and unpacks it into an empty staging folder. Every rule that keeps a package
//! from escaping its folder or filling the disk lives here, so all three kinds share it.

use std::collections::{HashMap, HashSet};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use serde_json::{Map, Value};
use zip::ZipArchive;
use zip::result::ZipError;

use super::{Kind, PackageId};

pub const MAX_ENTRIES: usize = 2_000;
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const THEME_HAS_CODE: &str =
    "This theme has code or SVG files. Only an admin who can upload plugins can upload it.";

const MAX_DEPTH: usize = 8;
const MAX_PATH_CHARS: usize = 200;
const MAX_NAME_CHARS: usize = 64;
const MAX_VERSION_CHARS: usize = 32;
const MB: u64 = 1024 * 1024;

const THEME_FILES: [&str; 13] = [
    "json", "css", "png", "gif", "jpg", "jpeg", "webp", "woff", "woff2", "ttf", "otf", "txt", "md",
];
pub const THEME_CODE_FILES: [&str; 4] = ["js", "mjs", "map", "svg"];
const CLIENT_PLUGIN_FILES: [&str; 20] = [
    "json", "js", "mjs", "map", "css", "png", "gif", "jpg", "jpeg", "webp", "svg", "woff", "woff2", "ttf", "otf",
    "txt", "md", "mp3", "ogg", "wav",
];
const SERVER_PLUGIN_FILES: [&str; 6] = ["dll", "pdb", "json", "xml", "txt", "md"];

fn file_types(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Theme => &THEME_FILES,
        Kind::ClientPlugin => &CLIENT_PLUGIN_FILES,
        Kind::ServerPlugin => &SERVER_PLUGIN_FILES,
    }
}

/// What the uploader may put in a package of one kind.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub kind: Kind,
    /// Themes may carry scripts and SVG files only for an admin who may also upload plugins.
    pub allow_code: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub unpacked_bytes: u64,
    pub file_bytes: u64,
}

#[derive(Debug)]
pub struct Unpacked {
    pub id: PackageId,
    pub name: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum UnpackError {
    #[error("{0}")]
    Refused(String),
    #[error("The package could not be unpacked: {0}")]
    Io(#[from] io::Error),
}

fn refused<T>(message: impl Into<String>) -> Result<T, UnpackError> {
    Err(UnpackError::Refused(message.into()))
}

/// Checks the upload against every rule and writes its files into `staging`, which must be a new empty folder.
/// On an error, `staging` may hold some files; the caller removes it.
pub fn unpack(
    upload: &Path,
    file_name: &str,
    policy: Policy,
    limits: Limits,
    staging: &Path,
) -> Result<Unpacked, UnpackError> {
    let shown = shown(file_name);
    match (policy.kind, extension(file_name).as_deref()) {
        (_, Some("zip")) => unpack_zip(upload, &shown, policy, limits, staging),
        (Kind::ServerPlugin, Some("dll")) => unpack_dll(upload, &shown, limits, staging),
        (Kind::ServerPlugin, _) => refused(format!("{shown} is not a .zip or .dll file.")),
        _ => refused(format!("{shown} is not a .zip file.")),
    }
}

fn unpack_dll(upload: &Path, file_name: &str, limits: Limits, staging: &Path) -> Result<Unpacked, UnpackError> {
    let stem = &file_name[..file_name.len() - ".dll".len()];
    let id = PackageId::parse(Kind::ServerPlugin, stem).ok_or_else(|| bad_id(Kind::ServerPlugin, stem))?;

    let mut total = 0;
    let target = staging.join(format!("{}.dll", id.as_str()));
    write_file(&mut File::open(upload)?, &target, file_name, true, limits, &mut total)?;

    Ok(Unpacked {
        id,
        name: None,
        version: None,
    })
}

struct Entry {
    index: usize,
    /// The name as the archive has it, for messages.
    raw: String,
    path: String,
    is_dir: bool,
}

fn unpack_zip(
    upload: &Path,
    file_name: &str,
    policy: Policy,
    limits: Limits,
    staging: &Path,
) -> Result<Unpacked, UnpackError> {
    let mut archive = match ZipArchive::new(File::open(upload)?) {
        Ok(archive) => archive,
        Err(_) => return refused(format!("{file_name} is not a valid .zip file.")),
    };
    if archive.len() > MAX_ENTRIES {
        return refused(format!(
            "The package has {} entries. At most {MAX_ENTRIES} are allowed.",
            archive.len()
        ));
    }
    if archive.has_duplicate_names() {
        return refused("The package has two entries with the same name.");
    }

    let mut entries = inspect(&archive, policy)?;
    let (id, manifest) = match policy.kind.manifest() {
        Some(manifest_name) => {
            let manifest = manifest_at_top(&mut archive, &mut entries, manifest_name, policy, limits)?;
            (manifest.id.clone(), Some(manifest))
        }
        None => (server_plugin_id(&mut entries, file_name)?, None),
    };
    let files: HashSet<&str> = entries
        .iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path.as_str())
        .collect();
    if let Some(manifest) = &manifest {
        check_manifest_paths(manifest, policy, &files)?;
    }

    let mut total = 0;
    for entry in &entries {
        let target = make_parents(staging, &entry.path)?;
        if entry.is_dir {
            make_dir(&target)?;
            continue;
        }
        let mut reader = match archive.by_index(entry.index) {
            Ok(reader) => reader,
            Err(error) => return refused(unreadable(&entry.raw, &error)),
        };
        let is_dll = extension(&entry.path).as_deref() == Some("dll");
        write_file(&mut reader, &target, &entry.raw, is_dll, limits, &mut total)?;
    }

    Ok(Unpacked {
        id,
        name: manifest.as_ref().and_then(|manifest| manifest.name.clone()),
        version: manifest.and_then(|manifest| manifest.version),
    })
}

/// Reads only the central directory: names, types, flags and modes. No file data yet.
fn inspect(archive: &ZipArchive<File>, policy: Policy) -> Result<Vec<Entry>, UnpackError> {
    let mut entries = Vec::new();
    let mut seen: HashMap<String, bool> = HashMap::new();

    for index in 0..archive.len() {
        let data = match archive.by_index_data(index) {
            Ok(data) => data,
            Err(error) => return refused(format!("The package could not be read: {error}.")),
        };
        let Ok(raw) = std::str::from_utf8(data.name_raw()) else {
            return refused(format!(
                "{} has a name that is not plain text.",
                shown(&String::from_utf8_lossy(data.name_raw()))
            ));
        };
        if is_extra_file(raw) {
            continue;
        }
        let is_dir = raw.ends_with('/');
        let path = raw.strip_suffix('/').unwrap_or(raw);

        if !is_clean_path(path) {
            return refused(format!(
                "{} has a path that is not allowed. Use relative paths of at most {MAX_DEPTH} levels and \
                 {MAX_PATH_CHARS} characters, made of letters, digits, '.', '_' and '-', with no part that \
                 starts or ends with a dot.",
                shown(raw)
            ));
        }
        if data.encrypted() {
            return refused(format!("{raw} is encrypted. Upload a package without a password."));
        }
        if !is_plain(data.unix_mode(), is_dir) || data.is_symlink() {
            return refused(format!(
                "{raw} is a link or another special file. Only plain files and folders are allowed."
            ));
        }
        if !is_dir {
            check_file_type(raw, path, policy)?;
        }
        remember(&mut seen, raw, path, is_dir)?;

        entries.push(Entry {
            index,
            raw: raw.to_owned(),
            path: path.to_owned(),
            is_dir,
        });
    }

    Ok(entries)
}

/// Mac and Windows add these files on their own; they are never part of a package.
fn is_extra_file(raw: &str) -> bool {
    let path = raw.strip_suffix('/').unwrap_or(raw);
    let name = path.rsplit('/').next().unwrap_or(path);

    path == "__MACOSX" || path.starts_with("__MACOSX/") || name == ".DS_Store" || name == "Thumbs.db"
}

/// A relative path whose parts use only `A-Z a-z 0-9 . _ -` and neither start nor end with a dot. This also
/// rules out `..`, `.`, a leading `/`, `\`, `:`, spaces, NUL and other control characters.
pub fn is_clean_path(path: &str) -> bool {
    let parts = path.split('/');

    !path.is_empty()
        && path.chars().count() <= MAX_PATH_CHARS
        && parts.clone().count() <= MAX_DEPTH
        && parts.into_iter().all(is_clean_part)
}

fn is_clean_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && !part.ends_with('.')
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Without a type in the mode, the entry is a plain file or folder by its name.
fn is_plain(unix_mode: Option<u32>, is_dir: bool) -> bool {
    match unix_mode.map(|mode| mode & 0o170000) {
        None | Some(0) => true,
        Some(0o040000) => is_dir,
        Some(0o100000) => !is_dir,
        Some(_) => false,
    }
}

fn check_file_type(raw: &str, path: &str, policy: Policy) -> Result<(), UnpackError> {
    let extension = extension(path).unwrap_or_default();
    if policy.kind == Kind::Theme && THEME_CODE_FILES.contains(&extension.as_str()) {
        return if policy.allow_code {
            Ok(())
        } else {
            refused(THEME_HAS_CODE)
        };
    }

    let allowed = file_types(policy.kind);
    if allowed.contains(&extension.as_str()) {
        Ok(())
    } else {
        refused(format!(
            "{raw} has a file type a {} may not hold. Allowed: {}.",
            policy.kind.noun(),
            allowed.join(", ")
        ))
    }
}

/// Paths are compared without case, so a package cannot hold `a.css` and `A.css`, or a file and a folder
/// with the same name, which would clash on a case-insensitive disk.
fn remember(seen: &mut HashMap<String, bool>, raw: &str, path: &str, is_dir: bool) -> Result<(), UnpackError> {
    let clash = || {
        refused(format!(
            "{raw} has the same name as another entry (names are compared without case)."
        ))
    };
    let lower = path.to_ascii_lowercase();

    let mut parent = String::new();
    for part in lower
        .split('/')
        .collect::<Vec<_>>()
        .split_last()
        .map_or(&[][..], |(_, parents)| parents)
    {
        if !parent.is_empty() {
            parent.push('/');
        }
        parent.push_str(part);
        if seen.insert(parent.clone(), true) == Some(false) {
            return clash();
        }
    }

    match seen.get(&lower) {
        Some(true) if is_dir => Ok(()),
        Some(_) => clash(),
        None => {
            seen.insert(lower, is_dir);
            Ok(())
        }
    }
}

/// The one folder every entry sits in, when there is one.
fn top_folder(entries: &[Entry]) -> Option<String> {
    let first = entries.first()?.path.split('/').next()?.to_owned();
    let inside = entries.iter().all(|entry| match entry.path.split_once('/') {
        Some((top, _)) => top == first,
        None => entry.is_dir && entry.path == first,
    });

    inside.then_some(first)
}

fn strip_top_folder(entries: &mut Vec<Entry>, folder: &str) {
    entries.retain(|entry| entry.path != folder);
    for entry in entries.iter_mut() {
        entry.path = entry.path[folder.len() + 1..].to_owned();
    }
}

fn manifest_at_top(
    archive: &mut ZipArchive<File>,
    entries: &mut Vec<Entry>,
    manifest_name: &str,
    policy: Policy,
    limits: Limits,
) -> Result<Manifest, UnpackError> {
    let at_top = |entries: &[Entry]| {
        entries
            .iter()
            .find(|entry| !entry.is_dir && entry.path == manifest_name)
            .map(|entry| (entry.index, entry.raw.clone()))
    };
    if at_top(entries).is_none()
        && let Some(folder) = top_folder(entries)
    {
        strip_top_folder(entries, &folder);
    }
    let Some((index, raw)) = at_top(entries) else {
        return refused(format!("{manifest_name} is missing at the top of the package."));
    };

    let mut reader = match archive.by_index(index) {
        Ok(reader) => reader,
        Err(error) => return refused(unreadable(&raw, &error)),
    };
    let limit = MAX_MANIFEST_BYTES.min(limits.file_bytes);
    let mut bytes = Vec::new();
    if let Err(error) = (&mut reader).take(limit + 1).read_to_end(&mut bytes) {
        return refused(format!("{raw} could not be read: {error}."));
    }
    if bytes.len() as u64 > limit {
        return refused(format!("{manifest_name} is larger than {}.", megabytes(limit)));
    }

    let manifest = Manifest::parse(policy.kind, &bytes).or_else(refused)?;
    if policy.kind == Kind::Theme && manifest.entry.is_some() && !policy.allow_code {
        return refused(THEME_HAS_CODE);
    }

    Ok(manifest)
}

fn check_manifest_paths(manifest: &Manifest, policy: Policy, files: &HashSet<&str>) -> Result<(), UnpackError> {
    let manifest_name = policy.kind.manifest().unwrap_or_default();
    for path in manifest.paths().or_else(refused)? {
        if !is_clean_path(path) || !files.contains(path) {
            return refused(format!(
                "{manifest_name} names \"{}\", which is not a file in the package.",
                shown(path)
            ));
        }
    }

    Ok(())
}

/// The id of a server plugin is the name of the zip, or of its one top folder, and `<id>.dll` must sit at the top.
fn server_plugin_id(entries: &mut Vec<Entry>, file_name: &str) -> Result<PackageId, UnpackError> {
    let top = top_folder(entries);
    if let Some(folder) = &top {
        strip_top_folder(entries, folder);
    }
    let stem = file_name[..file_name.len() - ".zip".len()].to_owned();
    let candidates: Vec<String> = top.into_iter().chain([stem]).collect();

    let found = candidates.iter().find(|candidate| {
        let dll = format!("{candidate}.dll");
        entries.iter().any(|entry| !entry.is_dir && entry.path == dll)
    });
    let Some(id) = found else {
        return refused(format!(
            "{}.dll must be at the top of the package. The plugin id is the name of the .zip or of its one top folder.",
            candidates[0]
        ));
    };

    PackageId::parse(Kind::ServerPlugin, id).ok_or_else(|| bad_id(Kind::ServerPlugin, id))
}

/// Creates the folders above `path` inside `staging` and returns the full target path.
fn make_parents(staging: &Path, path: &str) -> Result<std::path::PathBuf, UnpackError> {
    let mut target = staging.to_path_buf();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        target.push(part);
        if parts.peek().is_some() {
            make_dir(&target)?;
        }
    }

    Ok(target)
}

fn make_dir(path: &Path) -> Result<(), UnpackError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => return Ok(()),
        Ok(_) => return refused(format!("{} clashes with a file of the same name.", path.display())),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        Err(_) => {}
    }
    DirBuilder::new().mode(0o755).create(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o755))?;

    Ok(())
}

/// Copies one file and counts the bytes really read, so the sizes the archive declares do not matter.
/// Stops as soon as the file or the whole package passes its limit.
fn write_file(
    reader: &mut impl Read,
    target: &Path,
    name: &str,
    is_dll: bool,
    limits: Limits,
    total: &mut u64,
) -> Result<(), UnpackError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(target)?;
    file.set_permissions(Permissions::from_mode(0o644))?;

    let mut buffer = vec![0; 64 * 1024];
    let mut written: u64 = 0;
    let mut head = Vec::with_capacity(2);
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return refused(format!("{name} could not be unpacked: {error}.")),
        };
        written += read as u64;
        *total += read as u64;
        if written > limits.file_bytes {
            return refused(format!(
                "{name} is larger than {} when unpacked.",
                megabytes(limits.file_bytes)
            ));
        }
        if *total > limits.unpacked_bytes {
            return refused(format!(
                "The package is larger than {} when unpacked.",
                megabytes(limits.unpacked_bytes)
            ));
        }
        let wanted = 2 - head.len().min(2);
        head.extend_from_slice(&buffer[..read.min(wanted)]);
        file.write_all(&buffer[..read])?;
    }

    if is_dll && head != b"MZ" {
        return refused(format!("{name} is not a Windows .dll file."));
    }

    Ok(())
}

fn unreadable(raw: &str, error: &ZipError) -> String {
    match error {
        ZipError::UnsupportedArchive(_) => {
            format!("{raw} uses a zip feature the panel cannot read. Pack it again as a normal .zip.")
        }
        _ => format!("{raw} could not be read: {error}."),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(MB))
}

fn bad_id(kind: Kind, id: &str) -> UnpackError {
    UnpackError::Refused(format!("'{}' is not a valid id. {}", shown(id), kind.id_rule()))
}

/// The lowercase extension of the last part of a path.
fn extension(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;

    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, extension)| extension.to_ascii_lowercase())
}

/// A name from a package, with control characters made visible-safe for a message.
fn shown(name: &str) -> String {
    name.chars()
        .map(|character| if character.is_control() { '\u{fffd}' } else { character })
        .collect()
}

/// The fields of `theme.json` or `plugin.json` the panel uses.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: PackageId,
    pub name: Option<String>,
    pub version: Option<String>,
    pub authors: Vec<String>,
    /// `contract` of a theme, `api` of a client plugin.
    pub api: String,
    pub entry: Option<String>,
    fields: Map<String, Value>,
    kind: Kind,
}

impl Manifest {
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self, String> {
        let file = kind.manifest().unwrap_or("The manifest");
        let value: Value =
            serde_json::from_slice(bytes).map_err(|error| format!("{file} is not valid JSON: {error}."))?;
        let Value::Object(fields) = value else {
            return Err(format!("{file} must hold a JSON object."));
        };

        let id = match fields.get("id").and_then(Value::as_str) {
            Some(id) if Kind::is_reserved(id) => return Err(format!("{file} uses the reserved id '{id}'.")),
            Some(id) => PackageId::parse(kind, id)
                .ok_or_else(|| format!("The id '{}' in {file} is not valid. {}", shown(id), kind.id_rule()))?,
            None => return Err(format!("{file} needs an id. {}", kind.id_rule())),
        };
        let api_key = if kind == Kind::Theme { "contract" } else { "api" };
        let api = fields
            .get(api_key)
            .and_then(Value::as_str)
            .filter(|api| is_api_version(api))
            .ok_or_else(|| format!("{file} needs \"{api_key}\" with a version such as \"1.1\"."))?
            .to_owned();

        Ok(Self {
            id,
            name: text_field(&fields, "name", MAX_NAME_CHARS, file)?,
            version: text_field(&fields, "version", MAX_VERSION_CHARS, file)?,
            authors: fields
                .get("authors")
                .and_then(Value::as_array)
                .map(|authors| authors.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default(),
            api,
            entry: match fields.get("entry") {
                None => None,
                Some(Value::String(entry)) => Some(entry.clone()),
                Some(_) => return Err(format!("\"entry\" in {file} must be a file path.")),
            },
            fields,
            kind,
        })
    }

    /// Every file path the manifest names: `entry`, `styles`, `texts`, and the image files of a theme.
    pub fn paths(&self) -> Result<Vec<&str>, String> {
        let file = self.kind.manifest().unwrap_or("The manifest");
        let mut paths: Vec<&str> = self.entry.as_deref().into_iter().collect();

        match self.fields.get("styles") {
            None => {}
            Some(Value::Array(styles)) => {
                for style in styles {
                    paths.push(
                        style
                            .as_str()
                            .ok_or_else(|| format!("\"styles\" in {file} must be a list of file paths."))?,
                    );
                }
            }
            Some(_) => return Err(format!("\"styles\" in {file} must be a list of file paths.")),
        }
        match self.fields.get("texts") {
            None => {}
            Some(Value::Object(texts)) => {
                for text in texts.values() {
                    paths.push(
                        text.as_str()
                            .ok_or_else(|| format!("\"texts\" in {file} must name a file per language."))?,
                    );
                }
            }
            Some(_) => return Err(format!("\"texts\" in {file} must name a file per language.")),
        }
        if self.kind == Kind::Theme
            && let Some(Value::Object(images)) = self.fields.get("images")
        {
            paths.extend(images.values().filter_map(|image| match image {
                Value::String(file) => Some(file.as_str()),
                Value::Object(image) => image.get("file").and_then(Value::as_str),
                _ => None,
            }));
        }

        Ok(paths)
    }
}

fn text_field(fields: &Map<String, Value>, key: &str, max: usize, file: &str) -> Result<Option<String>, String> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.chars().count() <= max => Ok(Some(text.clone())),
        Some(_) => Err(format!("\"{key}\" in {file} must be text of at most {max} characters.")),
    }
}

/// `1.1`: digits, a dot, digits.
fn is_api_version(text: &str) -> bool {
    text.split_once('.').is_some_and(|(major, minor)| {
        [major, minor]
            .iter()
            .all(|part| !part.is_empty() && part.len() <= 9 && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_paths_are_relative_plain_and_short() {
        for path in [
            "theme.json",
            "styles/main.css",
            "a/b/c/d/e/f/g/h.css",
            "fonts/Pixel_1-2.woff2",
        ] {
            assert!(is_clean_path(path), "{path}");
        }
        for path in [
            "",
            "/abs.css",
            "a//b.css",
            "../x.css",
            "a/../b.css",
            "./a.css",
            ".hidden",
            "a/.b",
            "file.",
            "a b.css",
            "a\\b.css",
            "a:b.css",
            "nul\0.css",
            "tab\t.css",
            "a/b/c/d/e/f/g/h/i.css",
            "café.css",
        ] {
            assert!(!is_clean_path(path), "{path:?}");
        }
        assert!(!is_clean_path(&"a".repeat(201)));
    }

    #[test]
    fn only_plain_files_and_folders_pass_the_mode_check() {
        assert!(is_plain(None, false));
        assert!(is_plain(Some(0o100644), false));
        assert!(is_plain(Some(0o040755), true));
        assert!(!is_plain(Some(0o040755), false));
        assert!(!is_plain(Some(0o120777), false));
        assert!(!is_plain(Some(0o010644), false));
        assert!(!is_plain(Some(0o060644), false));
    }

    #[test]
    fn a_file_and_a_folder_with_the_same_name_clash_without_case() {
        let mut seen = HashMap::new();
        assert!(remember(&mut seen, "Styles/a.css", "Styles/a.css", false).is_ok());
        assert!(remember(&mut seen, "styles/", "styles", true).is_ok());
        assert!(remember(&mut seen, "STYLES", "STYLES", false).is_err());
        assert!(remember(&mut seen, "styles/A.CSS", "styles/A.CSS", false).is_err());
    }

    #[test]
    fn api_versions_are_two_numbers() {
        assert!(is_api_version("1.1"));
        assert!(is_api_version("10.23"));
        for text in ["1", "1.", ".1", "1.1.1", "a.1", "1.1 "] {
            assert!(!is_api_version(text), "{text}");
        }
    }
}
