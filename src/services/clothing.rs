use std::path::PathBuf;

pub struct Clothing {
    root: Option<PathBuf>,
    xml: Option<PathBuf>,
    backups: PathBuf,
}

impl Clothing {
    pub fn new(root: Option<PathBuf>, xml: Option<PathBuf>, backups: PathBuf) -> Self {
        Self { root, xml, backups }
    }
}
