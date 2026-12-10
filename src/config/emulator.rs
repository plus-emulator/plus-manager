use std::fmt;

use laravel::config::Section;

#[derive(Clone, Section)]
pub struct RconConfig {
    #[env("RCON_HOST", default = "127.0.0.1")]
    pub host: String,
    #[env("RCON_PORT", default = 30001)]
    pub port: u16,
    #[env("RCON_SECRET")]
    pub secret: Option<String>,
}

impl fmt::Debug for RconConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RconConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("secret", &self.secret.as_ref().map(|_| "[hidden]"))
            .finish()
    }
}

#[derive(Debug, Clone, Section)]
pub struct EmulatorConfig {
    #[env("EMULATOR_SERVICE", default = "plusemu")]
    pub service: String,
    #[env("EMULATOR_CONTROL_COMMAND")]
    pub control_command: Option<String>,
}
