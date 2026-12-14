use super::{HotelError, Result};
use crate::services::habbo_assets::metadata;
use std::fs::File;
#[cfg(unix)]
use std::fs::Permissions;
use std::io::{Cursor, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use zip::ZipArchive;

pub struct Bundle {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: f64,
    bytes: Vec<u8>,
    icon: Option<Vec<u8>>,
}

impl Bundle {
    pub fn new(name: &str, bytes: Vec<u8>, icon: Option<Vec<u8>>) -> Result<Self> {
        let data = metadata(&bytes).map_err(HotelError::Content)?;
        if data["name"].as_str() != Some(name) {
            return Err(HotelError::Content(format!(
                "The bundle must contain furniture named {name}."
            )));
        }
        let dimensions = &data["logic"]["model"]["dimensions"];
        let size = |axis: &str| {
            dimensions[axis]
                .as_f64()
                .filter(|n| (1.0..=64.0).contains(n) && n.fract() == 0.0)
                .unwrap_or(1.0) as i32
        };
        let z = dimensions["z"]
            .as_f64()
            .filter(|n| (0.0..=64.0).contains(n))
            .unwrap_or(0.0);
        Ok(Self {
            name: name.into(),
            x: size("x"),
            y: size("y"),
            z,
            bytes,
            icon,
        })
    }
}

type Download = (String, Vec<u8>, Option<Vec<u8>>);

pub fn unpack(names: &[String], archive: Vec<u8>) -> Result<Vec<Download>> {
    let invalid = || {
        HotelError::Content(
            "The download is missing an item or contains invalid files. Try a smaller selection.".into(),
        )
    };
    let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(|_| invalid())?;
    if zip.len() > 100 {
        return Err(invalid());
    }
    let mut remaining = 32 * 1024 * 1024;
    let mut items = Vec::new();
    for name in names {
        let mut bytes = Vec::new();
        zip.by_name(&format!("{name}.nitro"))
            .map_err(|_| invalid())?
            .take(remaining + 1)
            .read_to_end(&mut bytes)?;
        remaining = remaining.checked_sub(bytes.len() as u64).ok_or_else(invalid)?;
        let icon = if let Ok(file) = zip.by_name(&format!("icons/{name}_icon.png")) {
            let mut image = Vec::new();
            file.take(256 * 1024 + 1).read_to_end(&mut image)?;
            if !image.starts_with(b"\x89PNG\r\n\x1a\n") || image.len() > 256 * 1024 {
                return Err(invalid());
            }
            Some(image)
        } else {
            None
        };
        items.push((name.clone(), bytes, icon));
    }
    Ok(items)
}

pub struct StagedFiles(Vec<(NamedTempFile, PathBuf)>);
pub struct Published(Vec<(File, PathBuf)>);

impl StagedFiles {
    pub fn prepare(root: &Path, bundles: &[Bundle]) -> Result<Self> {
        let root = root.canonicalize()?;
        let mut files = Self(Vec::new());
        for bundle in bundles {
            files.stage(&root, "assets/furniture", format!("{}.hab", bundle.name), &bundle.bytes)?;
            if let Some(icon) = &bundle.icon {
                files.stage(
                    &root,
                    "c_images/hof_furni/icons",
                    format!("{}_icon.png", bundle.name),
                    icon,
                )?;
            }
        }
        Ok(files)
    }

    fn stage(&mut self, root: &Path, folder: &str, name: String, bytes: &[u8]) -> Result<()> {
        let dir = root.join(folder);
        if dir.canonicalize()? != dir {
            return Err(HotelError::Conflict);
        }
        let path = dir.join(name);
        if path.symlink_metadata().is_ok() {
            return Err(HotelError::Content(
                "An asset already exists. Nothing was replaced.".into(),
            ));
        }
        let mut temp = NamedTempFile::new_in(&dir)?;
        temp.write_all(bytes)?;
        #[cfg(unix)]
        temp.as_file().set_permissions(Permissions::from_mode(0o644))?;
        temp.as_file().sync_all()?;
        self.0.push((temp, path));
        Ok(())
    }

    pub fn publish(self) -> Result<Published> {
        let mut published = Published(Vec::new());
        for (temp, path) in self.0 {
            let file = temp.persist_noclobber(&path).map_err(|e| e.error)?;
            published.0.push((file, path));
        }
        Ok(published)
    }
}

impl Published {
    pub fn keep(mut self) {
        self.0.clear();
    }
}

impl Drop for Published {
    fn drop(&mut self) {
        for (file, path) in &self.0 {
            if path.symlink_metadata().is_ok_and(|m| m.is_file())
                && let Ok(saved) = file.try_clone().and_then(same_file::Handle::from_file)
                && let Ok(current) = same_file::Handle::from_path(path)
                && saved == current
            {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use zip::write::SimpleFileOptions;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn archive(icon: &[u8]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in [
            ("chair.nitro", b"chair".as_slice()),
            ("icons/chair_icon.png", icon),
            ("table.nitro", b"table"),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn unpacks_requested_bundles_in_order_with_optional_icons() {
        let items = unpack(&["table".into(), "chair".into()], archive(PNG)).unwrap();
        assert_eq!(
            items,
            vec![
                ("table".into(), b"table".to_vec(), None),
                ("chair".into(), b"chair".to_vec(), Some(PNG.to_vec())),
            ]
        );
    }

    #[test]
    fn rejects_missing_bundles_and_invalid_icons() {
        assert!(unpack(&["chair".into(), "sofa".into()], archive(PNG)).is_err());
        assert!(unpack(&["chair".into()], archive(b"invalid")).is_err());
    }

    fn stage(root: &Path) -> StagedFiles {
        fs::create_dir_all(root.join("assets/furniture")).unwrap();
        fs::create_dir_all(root.join("c_images/hof_furni/icons")).unwrap();
        let chair = Bundle {
            name: "chair".into(),
            x: 1,
            y: 1,
            z: 0.0,
            bytes: b"bundle".to_vec(),
            icon: Some(PNG.to_vec()),
        };
        StagedFiles::prepare(root, &[chair]).unwrap()
    }

    #[test]
    fn failed_publish_rolls_back_earlier_files_and_preserves_existing_icon() {
        let dir = tempfile::tempdir().unwrap();
        let files = stage(dir.path());
        let icon = dir.path().join("c_images/hof_furni/icons/chair_icon.png");
        fs::write(&icon, b"existing").unwrap();
        assert!(files.publish().is_err());
        assert_eq!(fs::read(icon).unwrap(), b"existing");
        assert!(!dir.path().join("assets/furniture/chair.hab").exists());
    }

    #[test]
    fn uncommitted_publish_removes_only_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let published = stage(dir.path()).publish().unwrap();
        let bundle = dir.path().join("assets/furniture/chair.hab");
        assert_eq!(fs::read(&bundle).unwrap(), b"bundle");
        fs::remove_file(&bundle).unwrap();
        fs::write(&bundle, b"replacement").unwrap();
        drop(published);
        assert_eq!(fs::read(bundle).unwrap(), b"replacement");
        assert!(!dir.path().join("c_images/hof_furni/icons/chair_icon.png").exists());
    }

    #[test]
    fn committed_publish_keeps_both_files() {
        let dir = tempfile::tempdir().unwrap();
        stage(dir.path()).publish().unwrap().keep();
        assert_eq!(
            fs::read(dir.path().join("assets/furniture/chair.hab")).unwrap(),
            b"bundle"
        );
        assert_eq!(
            fs::read(dir.path().join("c_images/hof_furni/icons/chair_icon.png")).unwrap(),
            PNG
        );
    }
}
