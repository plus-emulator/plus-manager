use std::io::{self, Write};
#[cfg(unix)]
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
    #[cfg(unix)]
    fchown(file, Some(metadata.uid()), Some(metadata.gid()))?;
    file.set_permissions(metadata.permissions())?;
    file.sync_all()?;
    Ok(staged)
}

pub(super) fn backup(folder: &Path, name: &str, contents: &str) -> io::Result<()> {
    use std::fs::{DirBuilder, OpenOptions};
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    let mut dirs = DirBuilder::new();
    #[cfg(unix)]
    dirs.mode(0o700);
    dirs.recursive(true).create(folder)?;
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    let mut backup = options.write(true).create_new(true).open(folder.join(name))?;
    backup.write_all(contents.as_bytes())?;
    backup.sync_all()
}
