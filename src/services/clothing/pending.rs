use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Import, metadata::Part, storage::Files};

#[derive(Serialize, Deserialize)]
pub struct Pending {
    pub name: String,
    pub revision: String,
    pub parts: Vec<Part>,
    digest: String,
}

impl Pending {
    pub fn from_import(import: &Import) -> Result<Self, String> {
        let bundle = import.bundle.as_deref().ok_or("Choose a clothing bundle.")?;
        let library = &import.library;
        Ok(Self {
            name: library.name.clone(),
            revision: library.revision.clone(),
            parts: library.parts.clone(),
            digest: hex::encode(Sha256::digest(bundle)),
        })
    }

    pub(super) fn verify(&self, files: &Files, import: &Import) -> Result<(), String> {
        let library = &import.library;
        if self.name != library.name
            || self.revision != library.revision
            || (!self.parts.is_empty()
                && (self.parts.len() != library.parts.len()
                    || !self.parts.iter().all(|part| library.parts.contains(part))))
        {
            return Err("The library, revision and parts must match the pending bundle.".into());
        }
        let digest = files.bundle_digest(&library.name)?;
        if self.parts.is_empty() && import.bundle.is_none() {
            return Err("Upload the original bundle with its full figure map and set data.".into());
        }
        if digest != self.digest
            || import
                .bundle
                .as_ref()
                .is_some_and(|bytes| hex::encode(Sha256::digest(bytes)) != digest)
        {
            return Err("The pending bundle changed. Check the original file before activating it.".into());
        }
        Ok(())
    }
}
