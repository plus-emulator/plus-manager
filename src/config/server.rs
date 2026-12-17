use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ServicesConfig {
    #[env("SERVICE_CONTROL_COMMAND")]
    pub control_command: Option<String>,
    #[env("SERVICES", default = "")]
    pub services: String,
    #[env("SERVICES_KEEP_RUNNING", default = "")]
    pub keep_running: String,
}

#[derive(Debug, Clone, Section)]
pub struct WebServerConfig {
    #[env("NGINX_CONFIG")]
    pub config: Option<String>,
    #[env("NGINX_CONTROL_COMMAND")]
    pub control_command: Option<String>,
    #[env("NGINX_SITE_LISTEN", default = "80")]
    pub site_listen: String,
    #[env("NGINX_BACKUPS", default = "storage/app/nginx-backups")]
    pub backups: String,
}

#[derive(Debug, Clone, Section)]
pub struct FirewallConfig {
    #[env("FIREWALL_COMMAND")]
    pub command: Option<String>,
    #[env("FIREWALL_PROTECTED_PORTS", default = "22")]
    pub protected_ports: String,
}

#[derive(Debug, Clone, Section)]
pub struct AssetsConfig {
    #[env("ASSET_ROOTS", default = "")]
    pub roots: String,
    #[env("ASSET_MAX_UPLOAD_MB", default = 64)]
    pub max_upload_mb: u64,
}

#[derive(Debug, Clone, Section)]
pub struct PackagesConfig {
    #[env("CLIENT_PATH")]
    pub client_path: Option<String>,
    #[env("CLIENT_UI_CONFIG")]
    pub client_ui_config: Option<String>,
    #[env("EMULATOR_PLUGINS_PATH")]
    pub emulator_plugins_path: Option<String>,
    #[env("PACKAGE_MAX_UPLOAD_MB", default = 32)]
    pub max_upload_mb: u64,
    #[env("PACKAGE_BACKUPS", default = "storage/app/package-backups")]
    pub backups: String,
    #[env("PACKAGE_MAX_UNPACKED_MB", default = 256)]
    pub max_unpacked_mb: u64,
    #[env("PACKAGE_MAX_FILE_MB", default = 64)]
    pub max_file_mb: u64,
}

#[derive(Debug, Clone, Section)]
pub struct MaintenanceConfig {
    #[env("MAINTENANCE_ENABLED", default = false)]
    pub enabled: bool,
}

#[derive(Debug, Clone, Section)]
pub struct R2Config {
    #[env("R2_CONFIG", default = "")]
    pub config: String,
    #[env("R2_BUCKET", default = "")]
    pub bucket: String,
    #[env("R2_RCLONE", default = "rclone")]
    pub rclone: String,
    #[env("R2_NIGHTLY", default = false)]
    pub nightly: bool,
}

#[derive(Debug, Clone, Section)]
pub struct SystemHelperConfig {
    #[env("SYSTEM_HELPER_PIPE")]
    pub pipe: Option<String>,
}

impl SystemHelperConfig {
    pub fn client(&self) -> Option<crate::services::system_helper::HelperClient> {
        self.pipe
            .as_deref()
            .map(str::trim)
            .filter(|pipe| !pipe.is_empty())
            .map(crate::services::system_helper::HelperClient::new)
    }
}
