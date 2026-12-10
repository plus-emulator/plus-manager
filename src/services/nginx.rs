use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::Serialize;
use tokio::sync::Mutex;

use crate::config::server::WebServerConfig;

const KEEP_BACKUPS: usize = 30;
/// Deeper blocks are skipped, so a hostile config cannot overflow the stack.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
    pub index: usize,
    pub names: Vec<String>,
    pub listen: Vec<String>,
    pub kind: Option<&'static str>,
    pub target: Option<String>,
    #[serde(skip)]
    span: (usize, usize),
}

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
}

/// Edits the nginx config in place, so a bind mount of the file keeps seeing it.
/// Every change runs the config test and a reload, and puts the old text back when either fails.
pub struct WebServer {
    config: WebServerConfig,
    control_command: Option<Vec<String>>,
    lock: Mutex<()>,
}

#[singleton]
async fn web_server(config: Section<WebServerConfig>) -> laravel::Result<WebServer> {
    Ok(WebServer::new(WebServerConfig::clone(&config)))
}

impl WebServer {
    pub fn new(config: WebServerConfig) -> Self {
        let control_command = config
            .control_command
            .as_deref()
            .map(|command| command.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
            .filter(|command| !command.is_empty());

        Self {
            config,
            control_command,
            lock: Mutex::new(()),
        }
    }

    pub fn configured(&self) -> bool {
        self.path().is_some()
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
        let path = self.path().ok_or(WebServerError::NotConfigured)?;

        tokio::fs::read_to_string(path)
            .await
            .map_err(|error| WebServerError::Io(format!("The config {} could not be read: {error}", path.display())))
    }

    pub async fn sites(&self) -> Result<Vec<Site>, WebServerError> {
        Ok(sites(&self.read().await?))
    }

    pub async fn save(&self, text: &str) -> Result<(), WebServerError> {
        let _guard = self.lock.lock().await;
        let old = self.read().await?;

        self.replace(&old, text).await
    }

    pub async fn add_site(&self, domain: &str, port: u16) -> Result<(), WebServerError> {
        let _guard = self.lock.lock().await;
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

        tokio::fs::write(path, text)
            .await
            .map_err(|error| WebServerError::Io(format!("The config {} could not be written: {error}", path.display())))
    }

    async fn keep_backup(&self, text: &str) -> Result<(), WebServerError> {
        let dir = self.backups_dir();
        let failed = |error: std::io::Error| WebServerError::Io(format!("The backup could not be written: {error}"));
        tokio::fs::create_dir_all(dir).await.map_err(failed)?;

        let micros = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_micros());
        tokio::fs::write(dir.join(format!("nginx-{micros}.conf")), text)
            .await
            .map_err(failed)?;

        for backup in self.backups().await.into_iter().skip(KEEP_BACKUPS) {
            let _ = tokio::fs::remove_file(dir.join(backup.name)).await;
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

        let output = result.error_output();
        let output = output.trim();
        Err(WebServerError::Command(if output.is_empty() {
            format!("The web server {action} failed.")
        } else {
            output.to_owned()
        }))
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
# Added by Plus Manager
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

/// Removes the block, the comment lines right above it, and one blank line after it.
fn remove_site(text: &str, site: &Site) -> String {
    let (start, end) = site.span;
    let mut start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    while start > 0 {
        let previous = text[..start - 1].rfind('\n').map_or(0, |index| index + 1);
        if !text[previous..start - 1].trim_start().starts_with('#') {
            break;
        }
        start = previous;
    }

    let mut end = text[end..].find('\n').map_or(text.len(), |index| end + index + 1);
    if let Some(blank) = text[end..].find('\n')
        && text[end..end + blank].trim().is_empty()
    {
        end += blank + 1;
    }

    format!("{}{}", &text[..start], &text[end..])
}

pub fn sites(text: &str) -> Vec<Site> {
    let statements = parse(text);
    let mut servers = Vec::new();
    collect_servers(&statements, &mut servers);

    servers
        .into_iter()
        .enumerate()
        .map(|(index, server)| {
            let children = server.children.as_deref().unwrap_or_default();
            let names = children
                .iter()
                .filter(|child| child.name() == Some("server_name"))
                .flat_map(|child| child.words[1..].iter().cloned())
                .collect();
            let listen = children
                .iter()
                .filter(|child| child.name() == Some("listen"))
                .map(|child| child.words[1..].join(" "))
                .collect();
            let (kind, target) = target(children);

            Site {
                index,
                names,
                listen,
                kind,
                target,
                span: (server.start, server.end),
            }
        })
        .collect()
}

fn collect_servers<'a>(statements: &'a [Statement], servers: &mut Vec<&'a Statement>) {
    for statement in statements {
        match (statement.name(), &statement.children) {
            (Some("server"), Some(_)) => servers.push(statement),
            (Some("http"), Some(children)) => collect_servers(children, servers),
            _ => {}
        }
    }
}

fn target(children: &[Statement]) -> (Option<&'static str>, Option<String>) {
    let main = children
        .iter()
        .find(|statement| statement.words == ["location", "/"])
        .and_then(|location| location.children.as_deref());
    if let Some(found @ (Some(_), _)) = main.map(target_in) {
        return found;
    }

    target_in(children)
}

fn target_in(children: &[Statement]) -> (Option<&'static str>, Option<String>) {
    if let Some(proxy) = find(children, "proxy_pass") {
        return (Some("proxy"), proxy.words.get(1).cloned());
    }
    if let Some(redirect) = find(children, "return") {
        return match redirect.words.len() {
            0..=2 => (Some("status"), redirect.words.get(1).cloned()),
            _ => (Some("redirect"), redirect.words.last().cloned()),
        };
    }
    if let Some(root) = find(children, "root") {
        return (Some("files"), root.words.get(1).cloned());
    }

    (None, None)
}

fn find<'a>(statements: &'a [Statement], name: &str) -> Option<&'a Statement> {
    statements.iter().find_map(|statement| {
        if statement.name() == Some(name) {
            return Some(statement);
        }

        statement.children.as_deref().and_then(|children| find(children, name))
    })
}

#[derive(Debug)]
struct Statement {
    words: Vec<String>,
    children: Option<Vec<Statement>>,
    start: usize,
    end: usize,
}

impl Statement {
    fn name(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }
}

#[derive(Debug)]
enum Token {
    Word(String, usize),
    End(usize),
    Open(usize),
    Close(usize),
}

fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'#' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            byte if byte.is_ascii_whitespace() => index += 1,
            b';' => {
                tokens.push(Token::End(index));
                index += 1;
            }
            b'{' => {
                tokens.push(Token::Open(index));
                index += 1;
            }
            b'}' => {
                tokens.push(Token::Close(index));
                index += 1;
            }
            quote @ (b'"' | b'\'') => {
                let start = index;
                index += 1;
                let mut word = Vec::new();
                while index < bytes.len() && bytes[index] != quote {
                    if bytes[index] == b'\\' && index + 1 < bytes.len() {
                        index += 1;
                    }
                    word.push(bytes[index]);
                    index += 1;
                }
                index += 1;
                tokens.push(Token::Word(String::from_utf8_lossy(&word).into_owned(), start));
            }
            _ => {
                let start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && !matches!(bytes[index], b';' | b'{' | b'}' | b'"' | b'\'')
                {
                    if bytes[index] == b'\\' && index + 1 < bytes.len() {
                        index += 1;
                    }
                    index += 1;
                }
                tokens.push(Token::Word(text[start..index].to_owned(), start));
            }
        }
    }

    tokens
}

fn parse(text: &str) -> Vec<Statement> {
    let tokens = tokens(text);
    let mut position = 0;

    block(&tokens, &mut position, 0)
}

fn block(tokens: &[Token], position: &mut usize, depth: usize) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut words = Vec::new();
    let mut start = None;

    while let Some(token) = tokens.get(*position) {
        *position += 1;
        match token {
            Token::Word(word, at) => {
                start.get_or_insert(*at);
                words.push(word.clone());
            }
            Token::End(at) => {
                if let Some(start) = start.take() {
                    statements.push(Statement {
                        words: std::mem::take(&mut words),
                        children: None,
                        start,
                        end: at + 1,
                    });
                }
            }
            Token::Open(at) => {
                let begin = start.take().unwrap_or(*at);
                let children = if depth < MAX_DEPTH {
                    block(tokens, position, depth + 1)
                } else {
                    skip_block(tokens, position);
                    Vec::new()
                };
                let end = match tokens.get(*position - 1) {
                    Some(Token::Close(close)) => close + 1,
                    _ => *at + 1,
                };
                statements.push(Statement {
                    words: std::mem::take(&mut words),
                    children: Some(children),
                    start: begin,
                    end,
                });
            }
            Token::Close(_) => return statements,
        }
    }

    statements
}

/// Moves past the `}` that closes the block that is open at `position`.
fn skip_block(tokens: &[Token], position: &mut usize) {
    let mut open = 1;
    while let Some(token) = tokens.get(*position) {
        *position += 1;
        match token {
            Token::Open(_) => open += 1,
            Token::Close(_) if open == 1 => return,
            Token::Close(_) => open -= 1,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_inside_http_is_a_site() {
        let found = sites("http {\n  upstream app { server 127.0.0.1:1; }\n  server { server_name a.example; }\n}\n");

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].names, vec!["a.example"]);
    }

    #[test]
    fn the_main_location_decides_what_a_site_does() {
        let found = sites(
            "server { server_name a.example;\n  location = /bench { proxy_pass http://127.0.0.1:1/bench; }\n  location / { proxy_pass http://127.0.0.1:2; }\n}",
        );

        assert_eq!(found[0].kind, Some("proxy"));
        assert_eq!(found[0].target.as_deref(), Some("http://127.0.0.1:2"));
    }

    #[test]
    fn a_status_return_has_no_url() {
        let found = sites("server { server_name a.example; return 444; }");

        assert_eq!(found[0].kind, Some("status"));
        assert_eq!(found[0].target.as_deref(), Some("444"));
    }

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
