use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, fchown};
use std::path::Path;

pub(super) fn replace(path: &Path, contents: &str) -> io::Result<()> {
    let target = path.canonicalize()?;
    stage(&target, contents)?.persist(target)?;
    Ok(())
}

pub(super) fn stage(target: &Path, contents: &str) -> io::Result<tempfile::NamedTempFile> {
    let metadata = target.symlink_metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular config file"));
    }

    let mut staged = tempfile::NamedTempFile::new_in(target.parent().unwrap_or(Path::new("/")))?;
    staged.write_all(contents.as_bytes())?;
    let file = staged.as_file();
    fchown(file, Some(metadata.uid()), Some(metadata.gid()))?;
    file.set_permissions(metadata.permissions())?;
    file.sync_all()?;
    Ok(staged)
}

pub(super) fn backup(folder: &Path, name: &str, contents: &str) -> io::Result<()> {
    use std::fs::{DirBuilder, OpenOptions};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let mut backup = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(folder.join(name))?;
    backup.write_all(contents.as_bytes())?;
    backup.sync_all()
}
