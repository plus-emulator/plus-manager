use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    Import,
    metadata::{Part, UNVERSIONED},
    storage::Files,
};
use crate::services::habbo_assets;

fn sprite_part(key: &str) -> Option<Part> {
    let mut fields = key.split('_');
    if fields.next()? != "h" || fields.next()?.is_empty() {
        return None;
    }
    let kind = fields.next()?;
    if !(1..=12).contains(&kind.len()) || !kind.bytes().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let id = fields.next()?.parse::<u32>().ok()?;
    fields.next()?.parse::<u8>().ok()?;
    fields.next()?.parse::<u16>().ok()?;
    if fields.next().is_some() || id == 0 || id > i32::MAX as u32 {
        return None;
    }
    Some(Part { kind: kind.into(), id })
}

fn artwork_parts(bundle: &[u8]) -> Result<Vec<Part>, String> {
    let metadata = habbo_assets::metadata(bundle)?;
    let Some(assets) = metadata["assets"].as_object() else {
        return Ok(Vec::new());
    };
    let mut parts = std::collections::BTreeSet::new();
    for part in assets.keys().filter_map(|key| sprite_part(key)) {
        parts.insert((part.id, part.kind));
        if parts.len() > 256 {
            return Err("The clothing artwork has too many distinct parts.".into());
        }
    }
    Ok(parts.into_iter().map(|(id, kind)| Part { kind, id }).collect())
}

#[derive(Serialize, Deserialize)]
pub struct Pending {
    pub name: String,
    pub revision: String,
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    published: Vec<Part>,
    digest: String,
}

impl Pending {
    pub fn from_import(import: &Import) -> Result<Self, String> {
        let bundle = import.bundle.as_deref().ok_or("Choose a clothing bundle.")?;
        let library = &import.library;
        let mut parts = library.parts.clone();
        let mut published = Vec::new();
        if library.revision != UNVERSIONED {
            let artwork = artwork_parts(bundle)?;
            if parts.is_empty() {
                parts = artwork;
            } else {
                for part in artwork {
                    if !parts.contains(&part)
                        && library.parts.iter().any(|p| p.id == part.id)
                        && library.parts.iter().any(|p| p.kind == part.kind)
                    {
                        parts.push(part);
                    }
                }
                if parts.len() > 256 {
                    return Err("The clothing artwork has too many distinct parts.".into());
                }
                if parts.len() != library.parts.len() {
                    published = library.parts.clone();
                }
            }
        }
        Ok(Self {
            name: library.name.clone(),
            revision: library.revision.clone(),
            parts,
            published,
            digest: hex::encode(Sha256::digest(bundle)),
        })
    }

    pub(super) fn verify(&self, files: &Files, import: &Import) -> Result<(), String> {
        let library = &import.library;
        let matches = |parts: &[Part]| {
            parts.len() == library.parts.len() && parts.iter().all(|part| library.parts.contains(part))
        };
        if self.name != library.name
            || self.revision != library.revision
            || (!self.parts.is_empty() && !matches(&self.parts) && !matches(&self.published))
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
