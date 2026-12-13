mod bundle;

use std::process::Stdio;
use std::time::Duration;

use laravel::config::Section;
use laravel::container::singleton;
use reqwest::{Client, RequestBuilder, Url, redirect::Policy};
use serde_json::Value;
use tokio::process::Command;

use crate::config::hotel::ContentConfig;
pub(super) use bundle::metadata;
pub use bundle::validate_hab;

const MAX_DOWNLOAD: usize = 16 * 1024 * 1024;
const UNAVAILABLE: &str = "Could not reach HabboAssets. Try again later.";
const CONVERSION: &str = "Conversion failed. Check the bundle and the configured hab-converter executable.";

pub struct HabboAssets {
    config: ContentConfig,
    client: Result<Client, reqwest::Error>,
    conversions: tokio::sync::Semaphore,
}

#[singleton]
async fn habbo_assets(config: Section<ContentConfig>) -> laravel::Result<HabboAssets> {
    Ok(HabboAssets::new(ContentConfig::clone(&config)))
}

impl HabboAssets {
    pub fn new(config: ContentConfig) -> Self {
        let client = Client::builder()
            .user_agent("PlusManager/0.1")
            .redirect(Policy::none())
            .https_only(true)
            .timeout(Duration::from_secs(15))
            .build();
        Self {
            config,
            client,
            conversions: tokio::sync::Semaphore::new(2),
        }
    }

    pub fn config(&self) -> &ContentConfig {
        &self.config
    }

    fn request(&self, url: Url) -> Result<RequestBuilder, String> {
        Ok(self.client.as_ref().map_err(|_| UNAVAILABLE)?.get(url))
    }

    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        if path.split('/').any(|part| !valid_name(part)) {
            return Err("Invalid API path.".into());
        }
        let prefix = if path.starts_with("imaging/") { "" } else { "api/v2/" };
        let url = Url::parse(&format!("https://www.habboassets.com/{prefix}{path}")).map_err(|_| UNAVAILABLE)?;
        let mut request = self.request(url)?.query(query).header("Accept", "application/json");
        if (path == "furniture" || path.starts_with("furniture/"))
            && let Some(token) = &self.config.token
        {
            request = request.bearer_auth(token);
        }
        let data = read(request, 4 * 1024 * 1024).await?;
        serde_json::from_slice(&data).map_err(|_| "HabboAssets returned invalid data.".into())
    }

    pub async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        let url = Url::parse(url)
            .ok()
            .filter(|url| {
                url.scheme() == "https"
                    && url.host_str() == Some("cdn.habboassets.com")
                    && url.port().is_none()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path().ends_with(".nitro")
            })
            .ok_or("Invalid bundle URL.")?;
        read(self.request(url)?, MAX_DOWNLOAD).await
    }

    pub(super) async fn furniture_archive(&self, names: &[String]) -> Result<Vec<u8>, String> {
        let url = Url::parse("https://www.habboassets.com/api/v2/furniture/zip").map_err(|_| UNAVAILABLE)?;
        read(
            self.request(url)?
                .query(&[("classnames", names.join(",")), ("format", "nitro".to_string())]),
            MAX_DOWNLOAD,
        )
        .await
    }

    pub async fn convert(&self, name: &str, nitro: &[u8]) -> Result<Vec<u8>, String> {
        if !valid_name(name) {
            return Err("Invalid asset name.".into());
        }
        let converter = self
            .config
            .converter
            .as_deref()
            .filter(|path| std::path::Path::new(path).is_absolute())
            .ok_or("Set HAB_CONVERTER to the converter path.")?;
        let _slot = self.conversions.acquire().await.map_err(|_| CONVERSION)?;
        let data = nitro.to_vec();
        tokio::task::spawn_blocking(move || bundle::validate_nitro(&data))
            .await
            .map_err(|_| CONVERSION)??;
        let temp = tempfile::tempdir().map_err(|_| CONVERSION)?;
        let source = temp.path().join(format!("{name}.nitro"));
        tokio::fs::write(&source, nitro).await.map_err(|_| CONVERSION)?;
        let mut command = Command::new(converter);
        command
            .arg(&source)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let status = tokio::time::timeout(Duration::from_secs(20), command.status())
            .await
            .map_err(|_| CONVERSION)?
            .map_err(|_| CONVERSION)?;
        if !status.success() {
            return Err(CONVERSION.into());
        }
        let output = source.with_extension("hab");
        if tokio::fs::metadata(&output).await.map_err(|_| CONVERSION)?.len() > MAX_DOWNLOAD as u64 {
            return Err(CONVERSION.into());
        }
        let bytes = tokio::fs::read(output).await.map_err(|_| CONVERSION)?;
        tokio::task::spawn_blocking(move || {
            validate_hab(&bytes)?;
            Ok(bytes)
        })
        .await
        .map_err(|_| CONVERSION)?
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

async fn read(request: RequestBuilder, limit: usize) -> Result<Vec<u8>, String> {
    let mut response = request.send().await.map_err(|_| UNAVAILABLE)?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 => return Err("HabboAssets denied access. Check the API token.".into()),
        429 => return Err("HabboAssets is busy. Wait a minute before trying again.".into()),
        _ => return Err(UNAVAILABLE.into()),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
        if bytes.len() + chunk.len() > limit {
            return Err("HabboAssets returned too much data.".into());
        }
        bytes.extend(chunk);
    }
    Ok(bytes)
}
