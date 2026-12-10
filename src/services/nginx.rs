use laravel::config::Section;
use laravel::container::singleton;

use crate::config::server::WebServerConfig;

pub struct WebServer {
    config: WebServerConfig,
}

#[singleton]
async fn web_server(config: Section<WebServerConfig>) -> laravel::Result<WebServer> {
    Ok(WebServer::new(WebServerConfig::clone(&config)))
}

impl WebServer {
    pub fn new(config: WebServerConfig) -> Self {
        Self { config }
    }
}
