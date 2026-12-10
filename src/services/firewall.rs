use laravel::config::Section;
use laravel::container::singleton;

use crate::config::server::FirewallConfig;

pub struct Firewall {
    config: FirewallConfig,
}

#[singleton]
async fn firewall(config: Section<FirewallConfig>) -> laravel::Result<Firewall> {
    Ok(Firewall::new(FirewallConfig::clone(&config)))
}

impl Firewall {
    pub fn new(config: FirewallConfig) -> Self {
        Self { config }
    }
}
