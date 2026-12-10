use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ServicesConfig {
    /// Called with `status`, `start`, `stop`, `restart` or `logs` and the service name.
    /// Without it, the panel uses systemd.
    #[env("SERVICE_CONTROL_COMMAND")]
    pub control_command: Option<String>,
    /// The services the panel lists, as `name=Label` pairs split by commas.
    #[env("SERVICES", default = "")]
    pub services: String,
    /// Services the panel may restart but never stop, split by commas.
    #[env("SERVICES_KEEP_RUNNING", default = "")]
    pub keep_running: String,
}

#[derive(Debug, Clone, Section)]
pub struct WebServerConfig {
    #[env("NGINX_CONFIG")]
    pub config: Option<String>,
    /// Called with `test` or `reload`. Without it, the panel runs `nginx -t` and `nginx -s reload`.
    #[env("NGINX_CONTROL_COMMAND")]
    pub control_command: Option<String>,
    #[env("NGINX_SITE_LISTEN", default = "80")]
    pub site_listen: String,
    #[env("NGINX_BACKUPS", default = "storage/app/nginx-backups")]
    pub backups: String,
}

#[derive(Debug, Clone, Section)]
pub struct FirewallConfig {
    /// The `ufw` command, for example `sudo -n ufw`.
    #[env("FIREWALL_COMMAND")]
    pub command: Option<String>,
    /// Ports the panel always keeps open, so nobody locks themselves out.
    #[env("FIREWALL_PROTECTED_PORTS", default = "22")]
    pub protected_ports: String,
}

#[derive(Debug, Clone, Section)]
pub struct AssetsConfig {
    /// The asset folders, as `Label=/absolute/path` pairs split by commas.
    #[env("ASSET_ROOTS", default = "")]
    pub roots: String,
    #[env("ASSET_MAX_UPLOAD_MB", default = 64)]
    pub max_upload_mb: u64,
}

#[derive(Debug, Clone, Section)]
pub struct PackagesConfig {
    /// The Volt client folder that holds `plugins/` and `themes/`.
    #[env("CLIENT_PATH")]
    pub client_path: Option<String>,
    /// The `ui-config.json` the hotel serves. Without it, the panel uses `<CLIENT_PATH>/ui-config.json`.
    #[env("CLIENT_UI_CONFIG")]
    pub client_ui_config: Option<String>,
    /// The `plugins` folder of the emulator. Without it, server plugins cannot be uploaded or deleted.
    #[env("EMULATOR_PLUGINS_PATH")]
    pub emulator_plugins_path: Option<String>,
    #[env("PACKAGE_MAX_UPLOAD_MB", default = 32)]
    pub max_upload_mb: u64,
    #[env("PACKAGE_BACKUPS", default = "storage/app/package-backups")]
    pub backups: String,
    /// The unpacked size of a whole package, counted from the bytes really read.
    #[env("PACKAGE_MAX_UNPACKED_MB", default = 256)]
    pub max_unpacked_mb: u64,
    #[env("PACKAGE_MAX_FILE_MB", default = 64)]
    pub max_file_mb: u64,
}
