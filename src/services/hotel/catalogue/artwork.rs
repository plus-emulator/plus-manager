use std::collections::{BTreeMap, BTreeSet};

use super::{HotelError, MySqlConnection, PageDetails, Result};
use crate::services::assets::Assets;
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct PageArtwork {
    icons: BTreeSet<i32>,
    images: BTreeSet<String>,
}

impl PageArtwork {
    pub async fn available(assets: &Assets) -> std::io::Result<Self> {
        let folders = ["catalogue-images", "catalogue-icons"].map(|key| assets.root(key).map(|root| root.path.clone()));
        tokio::task::spawn_blocking(move || {
            let mut choices = Self::default();
            for folder in folders.into_iter().flatten() {
                let Ok(entries) = std::fs::read_dir(folder) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let Ok(filename) = entry.file_name().into_string() else {
                        continue;
                    };
                    if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                        continue;
                    }
                    if let Some(name) = filename.strip_suffix(".gif")
                        && !name.is_empty()
                        && name.len() <= 200
                        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"_- ()".contains(&c))
                    {
                        choices.images.insert(name.to_owned());
                    } else if let Some(number) = filename.strip_prefix("icon_").and_then(|s| s.strip_suffix(".png"))
                        && let Ok(id) = number.parse::<i32>()
                        && id > 0
                        && id.to_string() == number
                    {
                        choices.icons.insert(id);
                    }
                }
            }
            choices
        })
        .await
        .map_err(std::io::Error::other)
    }
}

pub(super) struct ImageChanges(BTreeMap<u8, String>);

impl ImageChanges {
    pub async fn validate(details: &PageDetails, assets: &Assets) -> Result<Self> {
        let changes: BTreeMap<u8, String> = serde_json::from_str(details.image_changes.as_deref().unwrap_or("{}"))
            .map_err(|_| HotelError::Content("Choose the images again and retry.".into()))?;
        if changes.keys().any(|slot| *slot > 2) {
            return Err(HotelError::Content("Choose a supported page image slot.".into()));
        }
        let icon = details.icon.unwrap_or_default();
        if icon != 0 || changes.values().any(|name| !name.is_empty()) {
            let available = PageArtwork::available(assets).await?;
            if icon != 0 && !available.icons.contains(&icon) {
                return Err(HotelError::Content("Choose an available catalogue icon.".into()));
            }
            if changes
                .values()
                .any(|name| !name.is_empty() && !available.images.contains(name))
            {
                return Err(HotelError::Content("Choose an available catalogue image.".into()));
            }
        }
        Ok(Self(changes))
    }

    pub async fn save(&self, conn: &mut MySqlConnection, page: i32) -> Result<()> {
        let saved: BTreeSet<u8> = sqlx::query_scalar("SELECT slot FROM catalog_page_images WHERE page_id=?")
            .bind(page)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .collect();
        for (slot, image) in &self.0 {
            let change = match (saved.contains(slot), image.is_empty()) {
                (true, true) => sqlx::query("DELETE FROM catalog_page_images WHERE page_id=? AND slot=?"),
                (true, false) => {
                    sqlx::query("UPDATE catalog_page_images SET image=? WHERE page_id=? AND slot=?").bind(image)
                }
                (false, false) => {
                    sqlx::query("INSERT INTO catalog_page_images (image,page_id,slot) VALUES (?,?,?)").bind(image)
                }
                (false, true) => continue,
            };
            change.bind(page).bind(slot).execute(&mut *conn).await?;
        }
        Ok(())
    }
}
