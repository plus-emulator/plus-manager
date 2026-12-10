use laravel::config::Section;
use laravel::container::singleton;

use crate::config::server::AssetsConfig;

pub struct Assets {
    config: AssetsConfig,
}

#[singleton]
async fn assets(config: Section<AssetsConfig>) -> laravel::Result<Assets> {
    Ok(Assets::new(AssetsConfig::clone(&config)))
}

impl Assets {
    pub fn new(config: AssetsConfig) -> Self {
        Self { config }
    }
}
