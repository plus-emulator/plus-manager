use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct RconConfig {
    #[env("RCON_HOST", default = "127.0.0.1")]
    pub host: String,
    #[env("RCON_PORT", default = 30001)]
    pub port: u16,
    #[env("RCON_SECRET")]
    pub secret: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct EmulatorConfig {
    #[env("EMULATOR_SERVICE", default = "plusemu")]
    pub service: String,
}
