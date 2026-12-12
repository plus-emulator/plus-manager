use crate::config::hotel::ContentConfig;
use laravel::config::Section;
use laravel::container::singleton;
use serde_json::Value;

pub struct HabboAssets {
    config: ContentConfig,
}

#[singleton]
async fn habbo_assets(config: Section<ContentConfig>) -> laravel::Result<HabboAssets> {
    Ok(HabboAssets::new(ContentConfig::clone(&config)))
}

impl HabboAssets {
    pub fn new(config: ContentConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &ContentConfig {
        &self.config
    }

    pub async fn get(&self, _path: &str, _query: &[(&str, &str)]) -> Result<Value, String> {
        Err("Not implemented".into())
    }

    pub async fn download(&self, _url: &str) -> Result<Vec<u8>, String> {
        Err("Not implemented".into())
    }

    pub async fn convert(&self, _name: &str, _nitro: &[u8]) -> Result<Vec<u8>, String> {
        Err("Not implemented".into())
    }
}

pub fn validate_hab(_bytes: &[u8]) -> Result<(), String> {
    Err("Not implemented".into())
}
