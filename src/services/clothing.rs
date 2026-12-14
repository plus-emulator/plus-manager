mod metadata;
mod pending;
mod storage;
mod wardrobe;

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use laravel::{config::Section, container::singleton, http::UploadedFile, task};
use serde::Serialize;

use crate::config::{hotel::ContentConfig, server::PackagesConfig};
use crate::services::habbo_assets::{HabboAssets, validate_hab};
use metadata::{Library, valid_name, valid_revision};
use pending::Pending;
use storage::Files;
use wardrobe::{InstalledSet, Wardrobe};

const PER_PAGE: usize = 24;
const PROVIDER: &str = "https://cdn.habboassets.com/derived/clothing";
const INVALID_SELECTION: &str = "Choose up to 12 clothing libraries from the current results.";

#[derive(Clone)]
pub struct Clothing {
    root: Option<PathBuf>,
    xml: Option<PathBuf>,
    backups: PathBuf,
}

#[singleton]
async fn clothing(config: Section<ContentConfig>, packages: Section<PackagesConfig>) -> laravel::Result<Clothing> {
    Ok(Clothing::new(
        config.hotel_files.as_deref().map(PathBuf::from),
        config.figure_xml.as_deref().map(PathBuf::from),
        PathBuf::from(&packages.backups),
    ))
}

pub struct Rules {
    pub club: u8,
    pub selectable: bool,
    pub sellable: bool,
}

#[derive(Default)]
pub struct Listing {
    pub sets: Vec<InstalledSet>,
    pub pending: Vec<Pending>,
    pub set_types: Vec<serde_json::Value>,
    pub libraries: Vec<Preview>,
    pub total: usize,
    pub last_page: usize,
}

#[derive(Serialize)]
pub struct Preview {
    name: String,
    revision: String,
    preview: Option<String>,
    installed: bool,
    wearable: bool,
    downloadable: bool,
    pending: bool,
}

pub struct Import {
    library: Library,
    bundle: Option<Vec<u8>>,
}

impl Clothing {
    pub fn new(root: Option<PathBuf>, xml: Option<PathBuf>, backups: PathBuf) -> Self {
        Self { root, xml, backups }
    }

    pub async fn list(
        &self,
        provider: &HabboAssets,
        remote: bool,
        search: String,
        page: usize,
    ) -> Result<Listing, String> {
        if remote {
            let (installed, pending) = self
                .with_files(false, |wardrobe| Ok((wardrobe.names(), wardrobe.waiting()?)))
                .await?;
            return previews(provider, installed, pending, &search, page).await;
        }
        self.with_files(false, move |wardrobe| {
            let sets = wardrobe.installed(&search)?;
            let pending = wardrobe
                .waiting()?
                .into_iter()
                .filter(|item| item.name.to_ascii_lowercase().contains(&search.to_ascii_lowercase()))
                .collect();
            let total = sets.len();
            Ok(Listing {
                pending,
                set_types: wardrobe.set_types()?,
                sets: sets
                    .into_iter()
                    .skip(page.saturating_sub(1).saturating_mul(PER_PAGE))
                    .take(PER_PAGE)
                    .collect(),
                total,
                last_page: total.div_ceil(PER_PAGE).max(1),
                ..Default::default()
            })
        })
        .await
    }

    pub async fn edit(&self, kind: String, id: u32, rules: Rules) -> Result<(), String> {
        self.with_files(true, move |wardrobe| wardrobe.edit(&kind, id, rules))
            .await
    }

    pub async fn install(&self, imports: Vec<Import>) -> Result<String, String> {
        let names = imports
            .iter()
            .map(|item| item.library.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        self.with_files(true, move |wardrobe| wardrobe.add(imports)).await?;
        Ok(names)
    }

    async fn with_files<T: Send + 'static>(
        &self,
        write: bool,
        work: impl FnOnce(Wardrobe) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let config = self.clone();
        task::spawn_blocking(move || work(Wardrobe::load(Files::open(&config, write)?)?))
            .await
            .map_err(|_| "Could not process the clothing files.")?
    }
}

fn library_base(name: &str, revision: &str) -> String {
    format!("{PROVIDER}/{name}/{}/", revision.replace('%', "%25"))
}

async fn previews(
    provider: &HabboAssets,
    installed: HashSet<String>,
    pending: Vec<Pending>,
    search: &str,
    page: usize,
) -> Result<Listing, String> {
    let result = provider
        .get(
            "swfs/libraries",
            &[
                ("kind", "clothing"),
                ("search", search),
                ("page", &page.to_string()),
                ("per_page", &PER_PAGE.to_string()),
            ],
        )
        .await?;
    let libraries = result["data"]
        .as_array()
        .ok_or("HabboAssets returned no clothing list.")?
        .iter()
        .take(PER_PAGE)
        .filter_map(|row| {
            let name = row["name"].as_str().filter(|v| valid_name(v))?;
            let revision = row["revision"].as_str().filter(|v| valid_revision(v))?;
            let prefix = library_base(name, revision);
            let preview = row["preview"]
                .as_str()
                .filter(|v| v.starts_with(&prefix) && v.ends_with(".png") && !v.contains(".."))
                .map(str::to_owned);
            Some(Preview {
                name: name.into(),
                revision: revision.into(),
                preview,
                installed: installed.contains(&name.to_ascii_lowercase()),
                wearable: revision != metadata::UNVERSIONED && row["wearable"] == true,
                downloadable: row["nitro"] == format!("{prefix}{name}.nitro"),
                pending: pending.iter().any(|item| item.name.eq_ignore_ascii_case(name)),
            })
        })
        .collect();
    let total = result["meta"]["total"].as_u64().unwrap_or_default() as usize;
    Ok(Listing {
        libraries,
        total,
        last_page: total.div_ceil(PER_PAGE).max(1),
        ..Default::default()
    })
}

impl Import {
    pub fn pending(&self) -> bool {
        self.library.sets.is_empty()
    }

    async fn read_metadata(metadata: &UploadedFile, keep_pending: bool) -> Result<Library, String> {
        let bytes = metadata
            .bytes()
            .await
            .map_err(|_| "Could not read the clothing metadata.")?;
        let info = serde_json::from_slice(&bytes).map_err(|_| "Choose a clothing metadata JSON file.")?;
        Library::parse(&info, keep_pending)
    }

    pub async fn activate(name: &str, metadata: &UploadedFile) -> Result<Self, String> {
        let library = Self::read_metadata(metadata, false).await?;
        if library.name != name {
            return Err("Choose metadata for the selected pending library.".into());
        }
        Ok(Self { library, bundle: None })
    }

    pub async fn upload(
        provider: &HabboAssets,
        metadata: &UploadedFile,
        bundle: &UploadedFile,
        keep_pending: bool,
    ) -> Result<Self, String> {
        let library = Self::read_metadata(metadata, keep_pending).await?;
        let bundle_path = bundle.client_name();
        let nitro = bundle_path == format!("{}.nitro", library.name);
        if !nitro && bundle_path != format!("{}.hab", library.name) {
            return Err("The bundle name must match the library name in the metadata.".into());
        }
        let bytes = tokio::fs::read(bundle.path())
            .await
            .map_err(|_| "Could not read the clothing bundle.")?;
        let bundle = if nitro {
            provider.convert(&library.name, &bytes).await?
        } else {
            task::spawn_blocking(move || validate_hab(&bytes).map(|_| bytes))
                .await
                .map_err(|_| "Could not check the bundle.")??
        };
        Ok(Self {
            library,
            bundle: Some(bundle),
        })
    }

    pub async fn sync(provider: &HabboAssets, selection: &[String]) -> Result<Vec<Self>, String> {
        let mut names = HashSet::new();
        let mut selected = Vec::new();
        for entry in selection {
            let (name, revision) = entry
                .split_once(':')
                .filter(|(name, rev)| valid_name(name) && valid_revision(rev))
                .ok_or(INVALID_SELECTION)?;
            if !names.insert(name.to_ascii_lowercase()) {
                return Err(INVALID_SELECTION.into());
            }
            selected.push((name, revision));
        }
        tokio::time::timeout(Duration::from_secs(75), async {
            let mut imports = Vec::new();
            let mut total = 0;
            for (name, revision) in selected {
                let info = provider.get(&format!("imaging/info/clothing/{name}"), &[]).await?;
                let library = Library::parse(&info, true).map_err(|error| format!("{name}: {error}"))?;
                if library.name != name || library.revision != revision {
                    return Err(format!("{name} changed. Refresh the list before importing."));
                }
                let nitro = provider
                    .download(&format!("{}{name}.nitro", library_base(name, revision)))
                    .await?;
                let bundle = provider.convert(name, &nitro).await?;
                total += bundle.len();
                if total > 32 * 1024 * 1024 {
                    return Err("Choose a smaller batch. Clothing bundles may total up to 32 MB.".into());
                }
                imports.push(Self {
                    library,
                    bundle: Some(bundle),
                });
            }
            Ok(imports)
        })
        .await
        .map_err(|_| "The sync timed out. Try a smaller batch.")?
    }
}
