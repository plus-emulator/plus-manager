use laravel::config::Section;
use laravel::container::singleton;

use crate::config::server::PackagesConfig;

/// Unpacks uploaded themes and plugins safely and edits the theme and plugin keys of `ui-config.json`.
pub struct Packages {
    config: PackagesConfig,
}

#[singleton]
async fn packages(config: Section<PackagesConfig>) -> laravel::Result<Packages> {
    Ok(Packages::new(PackagesConfig::clone(&config)))
}

impl Packages {
    pub fn new(config: PackagesConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &PackagesConfig {
        &self.config
    }
}
