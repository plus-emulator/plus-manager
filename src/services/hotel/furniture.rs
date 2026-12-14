mod assets;
pub(super) mod icons;
#[cfg(test)]
mod tests;

use laravel::http::UploadedFile;
use serde::Serialize;
use sqlx::FromRow;
use std::collections::HashSet;
use std::fs::File;
use std::path::Path;
use std::time::Duration;
use tokio::sync::MutexGuard;

use super::{Hotel, HotelError, Result};
use crate::services::habbo_assets::{HabboAssets, valid_name};
use assets::{Bundle, StagedFiles};

#[derive(Serialize, FromRow)]
pub struct Item {
    id: u32,
    item_name: String,
    #[serde(skip)]
    revision: i32,
    #[sqlx(skip)]
    icon: Option<String>,
    name: String,
    description: String,
    kind: String,
    sprite_id: i32,
    width: i32,
    length: i32,
    allow_trade: bool,
    allow_gift: bool,
}

#[derive(Serialize)]
struct Selection {
    name: String,
    label: String,
    installed: bool,
    icon: Option<String>,
}

#[derive(Serialize)]
pub struct Suggestions {
    items: Vec<Selection>,
    more: bool,
}

const PAGE_SIZE: usize = 100;

enum Source {
    Feed,
    Archive,
}

impl Source {
    fn parse(&self, data: &serde_json::Value, search: &str) -> Result<Suggestions> {
        let rows = data["data"]
            .as_array()
            .ok_or_else(|| HotelError::Content("HabboAssets returned an unexpected furniture list.".into()))?;
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        let search = search.to_lowercase();
        for row in rows {
            let Some(name) = row["subject"].as_str().or_else(|| row["classname"].as_str()) else {
                continue;
            };
            let label = row["data"]["name"]
                .as_str()
                .or_else(|| row["name"].as_str())
                .unwrap_or(name);
            if name.len() > 70
                || !valid_name(name)
                || !seen.insert(name)
                || (matches!(self, Self::Feed)
                    && !name.to_lowercase().contains(&search)
                    && !label.to_lowercase().contains(&search))
            {
                continue;
            }
            items.push(Selection {
                name: name.into(),
                label: label.chars().take(100).collect(),
                installed: false,
                icon: icons::remote(row, name),
            });
        }
        let meta = &data["meta"];
        let more = match (meta["page"].as_u64(), meta["last_page"].as_u64()) {
            (Some(page), Some(last_page)) => page < last_page,
            _ => rows.len() >= PAGE_SIZE,
        };
        Ok(Suggestions { items, more })
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct Edit {
    #[validate(required, max_length(56))]
    name: String,
    #[validate(max_length(1024))]
    description: Option<String>,
    allow_trade: bool,
    allow_gift: bool,
}

pub fn names(input: &str) -> Option<Vec<String>> {
    let names: Vec<_> = input.split(',').map(str::trim).map(str::to_string).collect();
    if !(1..=25).contains(&names.len())
        || names.iter().any(|name| name.len() > 70 || !valid_name(name))
        || names.iter().collect::<HashSet<_>>().len() != names.len()
    {
        return None;
    }
    Some(names)
}

impl Hotel {
    pub async fn furniture(&self, provider: &HabboAssets, search: &str, offset: u32) -> Result<Vec<Item>> {
        let mut items = sqlx::query_as::<_, Item>(
            "SELECT id, item_name, revision, COALESCE(NULLIF(name, ''), public_name) AS name,
                    COALESCE(description, '') AS description, CAST(type AS CHAR) AS kind,
                    sprite_id, width, length, allow_trade, allow_gift
             FROM furniture
             WHERE type IN ('s', 'i') AND (item_name LIKE ? OR name LIKE ? OR id = ?)
             ORDER BY id DESC LIMIT 41 OFFSET ?",
        )
        .bind(format!("%{search}%"))
        .bind(format!("%{search}%"))
        .bind(search.parse::<u32>().ok())
        .bind(offset)
        .fetch_all(self.pool()?)
        .await?;
        icons::load(provider, move |icons| {
            for item in &mut items {
                item.icon = icons.get(&item.item_name, item.revision);
            }
            items
        })
        .await
    }

    pub async fn suggestions(&self, provider: &HabboAssets, page: u32, search: &str) -> Result<Suggestions> {
        let pool = self.pool()?;
        let page = page.to_string();
        let per_page = PAGE_SIZE.to_string();
        let source = if search.is_empty() || provider.config().token.is_none() {
            Source::Feed
        } else {
            Source::Archive
        };
        let data = match source {
            Source::Feed => {
                provider
                    .get(
                        "feed",
                        &[("category", "furniture"), ("per_page", &per_page), ("page", &page)],
                    )
                    .await
            }
            Source::Archive => {
                provider
                    .get(
                        "furniture",
                        &[("search", search), ("per_page", &per_page), ("page", &page)],
                    )
                    .await
            }
        }
        .map_err(HotelError::Content)?;
        let mut suggestions = source.parse(&data, search)?;
        if suggestions.items.is_empty() {
            return Ok(suggestions);
        }
        let existing: Vec<String> =
            sqlx::query_scalar("SELECT item_name FROM furniture WHERE FIND_IN_SET(item_name,?)>0")
                .bind(
                    suggestions
                        .items
                        .iter()
                        .map(|item| item.name.as_str())
                        .collect::<Vec<_>>()
                        .join(","),
                )
                .fetch_all(pool)
                .await?;
        for item in &mut suggestions.items {
            item.installed = existing.iter().any(|name| item.name.eq_ignore_ascii_case(name));
        }
        Ok(suggestions)
    }

    pub async fn edit_item(&self, id: u32, edit: &Edit) -> Result<String> {
        let result = sqlx::query(
            "UPDATE furniture
             SET name = ?, public_name = ?, description = ?, allow_trade = ?, tradeable = ?, allow_gift = ?
             WHERE id = ? AND type IN ('s', 'i')",
        )
        .bind(&edit.name)
        .bind(&edit.name)
        .bind(&edit.description)
        .bind(edit.allow_trade)
        .bind(edit.allow_trade)
        .bind(edit.allow_gift)
        .bind(id)
        .execute(self.pool()?)
        .await?;
        if result.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }
        Ok(id.to_string())
    }

    pub async fn upload(
        &self,
        provider: &HabboAssets,
        file: &UploadedFile,
        label: &str,
        wall: bool,
    ) -> Result<PreparedImport<'_>> {
        self.prepare(provider, Some(label), wall, async {
            let (name, extension) = file
                .client_name()
                .rsplit_once('.')
                .filter(|(name, ext)| valid_name(name) && name.len() <= 70 && matches!(*ext, "hab" | "nitro"))
                .ok_or_else(|| HotelError::Content("Choose a .hab or .nitro file with a valid class name.".into()))?;
            let bytes = tokio::fs::read(file.path()).await?;
            let bytes = if extension == "nitro" {
                provider.convert(name, &bytes).await.map_err(HotelError::Content)?
            } else {
                bytes
            };
            let name = name.to_owned();
            let bundle = blocking(move || Bundle::new(&name, bytes, None)).await?;
            Ok(vec![bundle])
        })
        .await
    }

    pub async fn sync(&self, provider: &HabboAssets, names: Vec<String>, wall: bool) -> Result<PreparedImport<'_>> {
        self.prepare(provider, None, wall, async {
            let archive = provider.furniture_archive(&names).await.map_err(HotelError::Content)?;
            let sources = blocking(move || assets::unpack(&names, archive)).await?;
            let mut bundles = Vec::new();
            for (name, nitro, icon) in sources {
                let bytes = provider.convert(&name, &nitro).await.map_err(HotelError::Content)?;
                bundles.push(blocking(move || Bundle::new(&name, bytes, icon)).await?);
            }
            Ok(bundles)
        })
        .await
    }

    async fn prepare(
        &self,
        provider: &HabboAssets,
        label: Option<&str>,
        wall: bool,
        load: impl Future<Output = Result<Vec<Bundle>>>,
    ) -> Result<PreparedImport<'_>> {
        let guard = self
            .imports
            .try_lock()
            .map_err(|_| HotelError::Content("Another furniture import is in progress. Try again later.".into()))?;
        let pool = self.pool()?;
        let root = provider
            .config()
            .hotel_files
            .as_deref()
            .map(Path::new)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| HotelError::Content("Set HOTEL_FILES_PATH before importing furniture.".into()))?
            .to_owned();

        let (bundles, files, lock) = tokio::time::timeout(Duration::from_secs(75), async {
            let bundles = load.await?;
            blocking(move || {
                let lock = File::open(&root)?;
                lock.try_lock().map_err(|_| {
                    HotelError::Content(
                        "Hotel files are in use. Try again after the current change or maintenance finishes.".into(),
                    )
                })?;
                let files = StagedFiles::prepare(&root, &bundles)?;
                Ok((bundles, files, lock))
            })
            .await
        })
        .await
        .map_err(|_| HotelError::Content("The furniture import timed out. Try a smaller selection.".into()))??;

        Ok(PreparedImport {
            pool,
            bundles,
            files,
            lock,
            _guard: guard,
            label: label.map(str::to_owned),
            wall,
        })
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| HotelError::Content("Could not process the furniture files.".into()))?
}

pub struct PreparedImport<'a> {
    pool: &'a sqlx::MySqlPool,
    bundles: Vec<Bundle>,
    files: StagedFiles,
    lock: File,
    _guard: MutexGuard<'a, ()>,
    label: Option<String>,
    wall: bool,
}

impl PreparedImport<'_> {
    pub async fn publish(self) -> Result<String> {
        let mut tx = self.pool.begin().await?;
        let kind = if self.wall { "i" } else { "s" };
        let mut sprite: i32 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sprite_id),0) FROM furniture WHERE type=? FOR UPDATE")
                .bind(kind)
                .fetch_one(&mut *tx)
                .await?;
        for bundle in &self.bundles {
            sprite = sprite.checked_add(1).ok_or(HotelError::Conflict)?;
            let existing = sqlx::query("SELECT id FROM furniture WHERE item_name=? LIMIT 1")
                .bind(&bundle.name)
                .fetch_optional(&mut *tx)
                .await?;
            if existing.is_some() {
                return Err(HotelError::Content(format!(
                    "{} is already installed. No items were added.",
                    bundle.name
                )));
            }
            let title = self.label.as_deref().unwrap_or(&bundle.name);
            sqlx::query(
                "INSERT INTO furniture (
                    item_name, public_name, name, type, width, length, xdim, ydim, height,
                    stack_height, sprite_id, has_furnidata, allow_recycle, allow_trade,
                    allow_marketplace_sell, allow_gift, tradeable, recyclable
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, 0, 0, 0, 0, 0)",
            )
            .bind(&bundle.name)
            .bind(title.chars().take(56).collect::<String>())
            .bind(title)
            .bind(kind)
            .bind(bundle.x)
            .bind(bundle.y)
            .bind(bundle.x)
            .bind(bundle.y)
            .bind(bundle.z)
            .bind(bundle.z)
            .bind(sprite)
            .execute(&mut *tx)
            .await?;
        }
        let (published, _lock) = blocking(move || Ok((self.files.publish()?, self.lock))).await?;
        tx.commit().await?;
        published.keep();
        Ok(self
            .bundles
            .into_iter()
            .map(|item| item.name)
            .collect::<Vec<_>>()
            .join(","))
    }
}
