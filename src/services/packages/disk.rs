#[cfg(unix)]
use std::fs::Permissions;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use laravel::time::{Dates, ZonedDateTime};

const STAGING_PREFIX: &str = ".incoming-";
const STALE_STAGING: Duration = Duration::from_secs(60 * 60);
pub const MAX_WALK_ENTRIES: usize = 5_000;

pub struct Staging {
    path: PathBuf,
    published: bool,
}

impl Staging {
    pub fn create(parent: &Path) -> io::Result<Self> {
        let path = parent.join(format!("{STAGING_PREFIX}{}", random_name()));
        private_dir(&path)?;

        Ok(Self { path, published: false })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn publish(mut self, target: &Path) -> io::Result<()> {
        #[cfg(unix)]
        fs::set_permissions(&self.path, Permissions::from_mode(0o755))?;
        fs::rename(&self.path, target)?;
        self.published = true;

        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub(in crate::services) fn explain(error: &io::Error) -> String {
    if error.kind() != io::ErrorKind::PermissionDenied {
        return error.to_string();
    }

    let command = if cfg!(windows) {
        "plusemu-update -UpdateManager in Administrator PowerShell"
    } else {
        "sudo plusemu-update --update-manager"
    };
    format!(
        "Plus Manager has no write access to the hotel files. To repair the access, run this on the server: {command}"
    )
}

pub fn remove_stale_staging(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(STAGING_PREFIX) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let stale = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > STALE_STAGING);
        if metadata.is_dir() && stale {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub fn create_backup(backups: &Path, kind_folder: &str, id: &str) -> io::Result<PathBuf> {
    let folder = backups.join(kind_folder);
    fs::create_dir_all(&folder)?;
    for _ in 0..100 {
        let path = folder.join(format!("{id}-{}", stamp()));
        match private_dir(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                std::thread::sleep(Duration::from_millis(1));
            }
            created => return created.map(|()| path),
        }
    }

    Err(io::Error::other("every backup name was taken"))
}

pub fn prune_backups(backups: &Path, kind_folder: &str, id: &str, keep: usize) {
    prune(&backups.join(kind_folder), keep, |name| {
        name.rsplit_once('-')
            .filter(|(owner, stamp)| *owner == id && is_stamp(stamp))
            .map(|(_, stamp)| stamp.to_owned())
    });
}

pub fn prune(folder: &Path, keep: usize, stamp_of: impl Fn(&str) -> Option<String>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            stamp_of(&name).map(|stamp| (stamp, entry.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, path) in found.into_iter().skip(keep) {
        let removed = match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(&path),
            Ok(_) => fs::remove_file(&path),
            Err(error) => Err(error),
        };
        if let Err(error) = removed {
            tracing::warn!(%error, path = %path.display(), "could not remove an old backup");
        }
    }
}

pub fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            if let Err(error) = copy_tree(from, to) {
                let _ = remove_tree(to);
                return Err(error);
            }
            remove_tree(from)
        }
        moved => moved,
    }
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(from)?;
    let kind = metadata.file_type();
    if kind.is_symlink() {
        #[cfg(unix)]
        return symlink(fs::read_link(from)?, to);
        #[cfg(windows)]
        return Err(io::Error::other("Cannot copy a link across volumes"));
    }
    if kind.is_dir() {
        private_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        return fs::set_permissions(to, metadata.permissions());
    }
    if !kind.is_file() {
        return Err(io::Error::other(format!("{} is not a plain file", from.display())));
    }

    let mut source = fs::File::open(from)?;
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.mode(metadata.permissions().mode());
    let mut target = options.write(true).create_new(true).open(to)?;
    io::copy(&mut source, &mut target)?;
    target.set_permissions(metadata.permissions())
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

pub fn is_real_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

#[derive(Debug, Default)]
pub struct Walk {
    pub size: u64,
    pub extensions: Vec<String>,
}

pub fn walk(folder: &Path) -> Walk {
    let mut walk = Walk::default();
    let mut seen = 0;
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_WALK_ENTRIES {
                return walk;
            }
            let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                walk.size += metadata.len();
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if let Some((_, extension)) = name.rsplit_once('.')
                    && !walk.extensions.iter().any(|known| known == extension)
                {
                    walk.extensions.push(extension.to_owned());
                }
            }
        }
    }

    walk
}

pub fn modified_seconds(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs())
}

pub fn stamp() -> String {
    stamp_at(&laravel::now())
}

fn stamp_at(time: &ZonedDateTime) -> String {
    time.format("%Y%m%dT%H%M%S%.6f")
}

fn is_stamp(text: &str) -> bool {
    text.len() == 22
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 => byte == b'T',
            15 => byte == b'.',
            _ => byte.is_ascii_digit(),
        })
}

pub fn random_name() -> String {
    laravel::str::random(32)
}

fn private_dir(path: &Path) -> io::Result<()> {
    let mut dirs = DirBuilder::new();
    #[cfg(unix)]
    dirs.mode(0o700);
    dirs.create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_has_the_shape_the_backups_sort_by() {
        let whole: ZonedDateTime = "2026-12-10T22:39:19+00:00[UTC]".parse().unwrap();
        let later: ZonedDateTime = "2026-12-10T22:39:19.000042+00:00[UTC]".parse().unwrap();

        assert_eq!(stamp_at(&whole), "20261210T223919.000000");
        assert_eq!(stamp_at(&later), "20261210T223919.000042");
        assert!(is_stamp(&stamp_at(&later)));
    }
}
