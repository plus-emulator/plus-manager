#[cfg(unix)]
use std::fs::Permissions;
use std::fs::{self, File};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::pending::Pending;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::{Clothing, Import};
use crate::services::{config_file, packages::disk};

const UNAVAILABLE: &str = "Check access to the hotel game data, avatar assets and emulator figuredata.xml.";
const MAX_FILE: u64 = 16 * 1024 * 1024;

pub(super) struct Files {
    _lock: File,
    pub data: String,
    pub map: String,
    pub xml: String,
    paths: [PathBuf; 4],
    pub pending: Option<String>,
    figures: PathBuf,
    backups: PathBuf,
}

impl Files {
    pub fn open(config: &Clothing, write: bool) -> Result<Self, String> {
        let root = config
            .root
            .as_ref()
            .filter(|p| p.is_absolute())
            .ok_or("Set HOTEL_FILES_PATH to the hotel-files folder.")?;
        let xml = config
            .xml
            .as_ref()
            .filter(|p| p.is_absolute())
            .ok_or("Set FIGURE_XML_PATH to the emulator's Config/figuredata.xml.")?;
        let gamedata = root.join("gamedata");
        let figures = root.join("assets/figure");
        if !disk::is_real_dir(root)
            || !disk::is_real_dir(&gamedata)
            || !disk::is_real_dir(&root.join("assets"))
            || !disk::is_real_dir(&figures)
        {
            return Err(UNAVAILABLE.into());
        }
        let lock = File::open(root).map_err(|_| UNAVAILABLE)?;
        if write { lock.try_lock() } else { lock.try_lock_shared() }.map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => {
                "Hotel files are in use. Try again after the current change or maintenance finishes."
            }
            std::fs::TryLockError::Error(_) => UNAVAILABLE,
        })?;
        let paths = [
            gamedata.join("FigureData.json"),
            gamedata.join("FigureMap.json"),
            xml.to_owned(),
            gamedata.join("ClothingPending.json"),
        ];
        Ok(Self {
            _lock: lock,
            data: read(&paths[0])?,
            map: read(&paths[1])?,
            xml: read(&paths[2])?,
            pending: match paths[3].symlink_metadata() {
                Ok(_) => Some(read(&paths[3])?),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(_) => return Err(UNAVAILABLE.into()),
            },
            paths,
            figures,
            backups: config.backups.clone(),
        })
    }

    pub fn waiting(&self) -> Result<Vec<Pending>, String> {
        serde_json::from_str(self.pending.as_deref().unwrap_or("[]"))
            .map_err(|_| "Check ClothingPending.json before importing clothing.".into())
    }

    pub fn bundle_digest(&self, name: &str) -> Result<String, String> {
        let path = self.figures.join(format!("{name}.hab"));
        if !disk::is_real_file(&path) {
            return Err("The pending clothing file is missing or is not a regular file.".into());
        }
        let mut digest = Sha256::new();
        let mut source = File::open(path).map_err(io_problem)?.take(MAX_FILE + 1);
        let mut bytes = [0u8; 16384];
        loop {
            let count = source.read(&mut bytes).map_err(io_problem)?;
            if count == 0 {
                break;
            }
            digest.update(&bytes[..count]);
        }
        Ok(hex::encode(digest.finalize()))
    }

    pub fn publish(
        &self,
        data: Option<&str>,
        map: Option<&str>,
        xml: Option<&str>,
        waiting: Option<&str>,
        imports: Vec<Import>,
    ) -> Result<(), String> {
        let mut pending = Vec::new();
        for import in imports {
            let Some(bundle) = import.bundle else {
                continue;
            };
            let path = self.figures.join(format!("{}.hab", import.library.name));
            if path.symlink_metadata().is_ok() {
                return Err(format!(
                    "{} already has a bundle. No files changed.",
                    import.library.name
                ));
            }
            pending.push(Change::new_file(path, &bundle, 0o644).map_err(io_problem)?);
        }
        let changes = [
            (1, "FigureMap.json", self.map.as_str(), map),
            (2, "figuredata.xml", self.xml.as_str(), xml),
            (0, "FigureData.json", self.data.as_str(), data),
            (
                3,
                "ClothingPending.json",
                self.pending.as_deref().unwrap_or("[]"),
                waiting,
            ),
        ];
        for (index, name, original, updated) in changes {
            let Some(updated) = updated else { continue };
            if updated.len() as u64 > MAX_FILE {
                return Err(format!("{name} would exceed 16 MB."));
            }
            let target = &self.paths[index];
            if index == 3 && self.pending.is_none() {
                pending.push(Change::new_file(target.clone(), updated.as_bytes(), 0o600).map_err(io_problem)?);
                continue;
            }
            if read(target)? != original {
                return Err("The hotel files changed. Reload the page and try again.".into());
            }
            pending.push(Change {
                path: target.clone(),
                staged: config_file::stage(target, updated).map_err(io_problem)?,
                restore: Some(config_file::stage(target, original).map_err(io_problem)?),
            });
        }
        let folder = disk::create_backup(&self.backups, "clothing", "figures").map_err(io_problem)?;
        for (_, name, original, updated) in changes {
            if updated.is_some()
                && let Err(error) = config_file::backup(&folder, name, original)
            {
                let _ = fs::remove_dir_all(&folder);
                return Err(io_problem(error));
            }
        }
        disk::prune_backups(&self.backups, "clothing", "figures", 10);
        publish(pending)
    }
}

fn read(path: &Path) -> Result<String, String> {
    if !disk::is_real_file(path) {
        return Err(UNAVAILABLE.into());
    }
    let mut text = String::new();
    File::open(path)
        .and_then(|f| f.take(MAX_FILE + 1).read_to_string(&mut text))
        .map_err(|_| UNAVAILABLE)?;
    if text.len() as u64 > MAX_FILE {
        return Err("A clothing data file is larger than 16 MB.".into());
    }
    Ok(text)
}

struct Change {
    path: PathBuf,
    staged: NamedTempFile,
    restore: Option<NamedTempFile>,
}

impl Change {
    fn new_file(path: PathBuf, bytes: &[u8], _mode: u32) -> io::Result<Self> {
        let mut staged =
            NamedTempFile::new_in(path.parent().ok_or_else(|| io::Error::other("Missing figure folder"))?)?;
        staged.write_all(bytes)?;
        #[cfg(unix)]
        staged.as_file().set_permissions(Permissions::from_mode(_mode))?;
        staged.as_file().sync_all()?;
        Ok(Self {
            path,
            staged,
            restore: None,
        })
    }
}

fn publish(changes: Vec<Change>) -> Result<(), String> {
    let mut published: Vec<(PathBuf, Option<NamedTempFile>)> = Vec::new();
    for Change { path, staged, restore } in changes {
        let result = if restore.is_some() {
            staged.persist(&path)
        } else {
            staged.persist_noclobber(&path)
        };
        if let Err(error) = result {
            let mut failed = false;
            for (path, original) in published.into_iter().rev() {
                failed |= match original {
                    Some(original) => original.persist(path).is_err(),
                    None => fs::remove_file(path).is_err(),
                };
            }
            if failed {
                return Err("The import failed and some files could not be restored. Check the clothing backup before restarting the emulator.".into());
            }
            return Err(io_problem(error.error));
        }
        published.push((path, restore));
    }
    Ok(())
}

fn io_problem(error: io::Error) -> String {
    tracing::error!(%error, "could not save clothing files");
    "Could not save the clothing files. Check folder permissions and available disk space.".into()
}
