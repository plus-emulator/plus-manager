mod sites;

use sites::remove_site;
pub use sites::{Site, sites};

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::Serialize;
use tokio::sync::Mutex;

use crate::config::server::{SystemHelperConfig, WebServerConfig};
use crate::services::system_helper::{HelperClient, HelperSite, Request};

const KEEP_BACKUPS: usize = 30;

#[derive(Debug, Clone, Serialize)]
pub struct Backup {
    pub name: String,
    pub size: u64,
    pub created_at: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum WebServerError {
    #[error("No web server config is set.")]
    NotConfigured,
    #[error("This site changed. Reload the page and try again.")]
    Changed,
    #[error("This backup does not exist.")]
    NotFound,
    #[error("This domain already has a site.")]
    Exists,
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Command(String),
    #[error("IIS has no config file to edit in the panel. Add and remove sites on the Web server page.")]
    Iis,
}

pub struct WebServer {
    config: WebServerConfig,
    iis: Option<HelperClient>,
    control_command: Option<Vec<String>>,
    lock: Mutex<()>,
}

#[singleton]
async fn web_server(
    config: Section<WebServerConfig>,
    helper: Section<SystemHelperConfig>,
) -> laravel::Result<WebServer> {
    let config = WebServerConfig::clone(&config);
    Ok(match helper.client() {
        Some(helper) => WebServer::with_helper(config, helper),
        None => WebServer::new(config),
    })
}

impl WebServer {
    pub fn new(config: WebServerConfig) -> Self {
        let control_command = super::command_args(config.control_command.as_deref());

        Self {
            config,
            iis: None,
            control_command,
            lock: Mutex::new(()),
        }
    }

    pub fn with_helper(config: WebServerConfig, helper: HelperClient) -> Self {
        Self {
            iis: Some(helper),
            ..Self::new(config)
        }
    }

    pub fn configured(&self) -> bool {
        self.iis.is_some() || self.path().is_some()
    }

    pub fn editable(&self) -> bool {
        self.iis.is_none()
    }

    fn path(&self) -> Option<&Path> {
        self.config
            .config
            .as_deref()
            .filter(|path| !path.trim().is_empty())
            .map(Path::new)
    }

    fn backups_dir(&self) -> &Path {
        Path::new(&self.config.backups)
    }

    pub async fn read(&self) -> Result<String, WebServerError> {
        if self.iis.is_some() {
            return Err(WebServerError::Iis);
        }
        let path = self.path().ok_or(WebServerError::NotConfigured)?;

        tokio::fs::read_to_string(path)
            .await
            .map_err(|error| WebServerError::Io(format!("The config {} could not be read: {error}", path.display())))
    }

    pub async fn sites(&self) -> Result<Vec<Site>, WebServerError> {
        let Some(helper) = &self.iis else {
            return Ok(sites(&self.read().await?));
        };
        let listed: Vec<HelperSite> = helper.send(&Request::Sites).await.map_err(WebServerError::Command)?;
        Ok(listed
            .into_iter()
            .enumerate()
            .map(|(index, site)| Site::proxy(index, site.domain, site.bindings, site.port))
            .collect())
    }

    pub async fn save(&self, text: &str) -> Result<(), WebServerError> {
        let _guard = self.lock.lock().await;
        let old = self.read().await?;

        self.replace(&old, text).await
    }

    pub async fn add_site(&self, domain: &str, port: u16) -> Result<(), WebServerError> {
        let _guard = self.lock.lock().await;
        if let Some(helper) = &self.iis {
            if self
                .sites()
                .await?
                .iter()
                .any(|site| site.names.iter().any(|name| name == domain))
            {
                return Err(WebServerError::Exists);
            }
            let request = Request::SiteAdd {
                domain: domain.to_owned(),
                port,
            };
            return helper
                .send::<serde_json::Value>(&request)
                .await
                .map(|_| ())
                .map_err(WebServerError::Command);
        }
        let old = self.read().await?;
        if sites(&old)
            .iter()
            .any(|site| site.names.iter().any(|name| name == domain))
        {
            return Err(WebServerError::Exists);
        }
        let new = add_site(&old, domain, port, &self.config.site_listen);

        self.replace(&old, &new).await
    }

    pub async fn delete_site(&self, index: usize, name: &str) -> Result<(), WebServerError> {
        let _guard = self.lock.lock().await;
        if let Some(helper) = &self.iis {
            let site = self
                .sites()
                .await?
                .into_iter()
                .find(|site| site.index == index && site.names.iter().any(|other| other == name))
                .ok_or(WebServerError::Changed)?;
            let request = Request::SiteDelete {
                domain: site.names[0].clone(),
            };
            return helper
                .send::<serde_json::Value>(&request)
                .await
                .map(|_| ())
                .map_err(WebServerError::Command);
        }
        let old = self.read().await?;
        let site = sites(&old)
            .into_iter()
            .find(|site| site.index == index && site.names.iter().any(|other| other == name))
            .ok_or(WebServerError::Changed)?;
        let new = remove_site(&old, &site);

        self.replace(&old, &new).await
    }

    pub async fn restore(&self, name: &str) -> Result<(), WebServerError> {
        if !valid_backup_name(name) {
            return Err(WebServerError::NotFound);
        }
        let text = tokio::fs::read_to_string(self.backups_dir().join(name))
            .await
            .map_err(|_| WebServerError::NotFound)?;

        let _guard = self.lock.lock().await;
        let old = self.read().await?;

        self.replace(&old, &text).await
    }

    pub async fn backups(&self) -> Vec<Backup> {
        if self.iis.is_some() {
            return Vec::new();
        }
        let Ok(mut entries) = tokio::fs::read_dir(self.backups_dir()).await else {
            return Vec::new();
        };

        let mut backups = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !valid_backup_name(&name) {
                continue;
            }
            let Ok(metadata) = entry.metadata().await else {
                continue;
            };
            backups.push(Backup {
                name,
                size: metadata.len(),
                created_at: metadata.modified().map(seconds).unwrap_or(0),
            });
        }
        backups.sort_by(|a, b| b.name.cmp(&a.name));

        backups
    }

    async fn replace(&self, old: &str, new: &str) -> Result<(), WebServerError> {
        self.keep_backup(old).await?;
        self.write(new).await?;

        if let Err(error) = self.control("test").await {
            self.write(old).await?;
            let _ = self.control("test").await;

            return Err(error);
        }

        if let Err(error) = self.control("reload").await {
            self.write(old).await?;
            let _ = self.control("reload").await;

            return Err(error);
        }

        Ok(())
    }

    async fn write(&self, text: &str) -> Result<(), WebServerError> {
        let path = self.path().ok_or(WebServerError::NotConfigured)?;

        let target = path.to_owned();
        let contents = text.to_owned();

        laravel::task::spawn_blocking(move || super::config_file::replace(&target, &contents))
            .await
            .map_err(|error| WebServerError::Io(error.to_string()))?
            .map_err(|error| WebServerError::Io(format!("The config {} could not be written: {error}", path.display())))
    }

    async fn keep_backup(&self, text: &str) -> Result<(), WebServerError> {
        let dir = self.backups_dir().to_owned();
        let contents = text.to_owned();
        let micros = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_micros());
        laravel::task::spawn_blocking(move || {
            super::config_file::backup(&dir, &format!("nginx-{micros}.conf"), &contents)
        })
        .await
        .map_err(|error| WebServerError::Io(error.to_string()))?
        .map_err(|error| WebServerError::Io(format!("The backup could not be written: {error}")))?;

        for backup in self.backups().await.into_iter().skip(KEEP_BACKUPS) {
            let _ = tokio::fs::remove_file(self.backups_dir().join(backup.name)).await;
        }

        Ok(())
    }

    async fn control(&self, action: &str) -> Result<(), WebServerError> {
        let command: Vec<String> = match (&self.control_command, action) {
            (Some(command), _) => command.iter().cloned().chain([action.to_owned()]).collect(),
            (None, "test") => vec!["nginx".into(), "-t".into()],
            (None, _) => vec!["nginx".into(), "-s".into(), "reload".into()],
        };

        let result = Process::new(command)
            .timeout(1.minutes())
            .run()
            .await
            .map_err(|error| WebServerError::Command(format!("The web server {action} could not run: {error}")))?;

        if result.successful() {
            return Ok(());
        }

        Err(WebServerError::Command(super::command_failure(
            &result.error_output(),
            format!("The web server {action} failed."),
        )))
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn valid_backup_name(name: &str) -> bool {
    name.starts_with("nginx-")
        && name.ends_with(".conf")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && !name.contains("..")
}

pub fn valid_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();

    domain.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.chars().all(|c| c.is_ascii_lowercase()))
}

fn add_site(text: &str, domain: &str, port: u16, listen: &str) -> String {
    let mut text = text.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }

    text.push_str(&format!(
        "
server {{
    listen {listen};
    server_name {domain};
    server_tokens off;

    location / {{
        proxy_pass http://127.0.0.1:{port};
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $http_connection;
    }}
}}
"
    ));

    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_are_lowercase_host_names() {
        assert!(valid_domain("manager.plusemu.dev"));
        assert!(valid_domain("a-b.example.com"));
        assert!(!valid_domain("Example.com"));
        assert!(!valid_domain("example"));
        assert!(!valid_domain("a..com"));
        assert!(!valid_domain("example.c0m"));
    }
}
