use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Proxies {
    /// IP addresses or networks of the proxies in front of the panel, such as nginx.
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted: Vec<String>,
}
