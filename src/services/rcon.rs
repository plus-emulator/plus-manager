use std::sync::Mutex;
use std::time::Duration;

use laravel::config::Section;
use laravel::container::singleton;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::config::emulator::RconConfig;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
const READ_TIMEOUT: Duration = Duration::from_secs(3);
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_REPLY_BYTES: u64 = 64 * 1024;
const PLUGINS_COMMAND: &str = "plugins";

pub struct Reload {
    pub key: &'static str,
    pub command: &'static str,
    pub label: &'static str,
}

pub const RELOADS: [Reload; 9] = [
    Reload {
        key: "catalog",
        command: "reload_catalog",
        label: "Catalog",
    },
    Reload {
        key: "items",
        command: "reload_items",
        label: "Furniture",
    },
    Reload {
        key: "navigator",
        command: "reload_navigator",
        label: "Navigator",
    },
    Reload {
        key: "ranks",
        command: "reload_ranks",
        label: "Ranks and permissions",
    },
    Reload {
        key: "server_settings",
        command: "reload_server_settings",
        label: "Server settings",
    },
    Reload {
        key: "filter",
        command: "reload_filter",
        label: "Word filter",
    },
    Reload {
        key: "bans",
        command: "reload_bans",
        label: "Bans",
    },
    Reload {
        key: "quests",
        command: "reload_quests",
        label: "Quests",
    },
    Reload {
        key: "vouchers",
        command: "reload_vouchers",
        label: "Vouchers",
    },
];

impl Reload {
    pub fn find(key: &str) -> Option<&'static Reload> {
        RELOADS.iter().find(|reload| reload.key == key)
    }
}

/// A plugin id as the emulator accepts it: a lowercase letter, then 2 to 23 lowercase letters or digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginId(String);

impl PluginId {
    pub fn parse(id: &str) -> Option<Self> {
        let mut characters = id.chars();
        let valid = (3..=24).contains(&id.len())
            && characters.next().is_some_and(|first| first.is_ascii_lowercase())
            && characters.all(|character| character.is_ascii_lowercase() || character.is_ascii_digit());

        valid.then(|| Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for PluginId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;

        Self::parse(&id).ok_or_else(|| serde::de::Error::custom("not a plugin id"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plugin {
    pub id: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub state: String,
    pub detail: String,
    pub enabled: bool,
    pub can_toggle: bool,
    /// The plugin's files are in the emulator's plugins folder, so the panel may delete them.
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RconReply {
    pub status: i64,
    pub message: String,
    pub result: Vec<String>,
    pub detail: Option<String>,
}

/// The emulator leaves out `result` and `detail` when they are null.
#[derive(Deserialize)]
struct WireReply {
    status: i64,
    message: String,
    #[serde(default)]
    result: Option<Vec<String>>,
    #[serde(default)]
    detail: Option<String>,
}

impl RconReply {
    /// The result lines when the emulator ran the command, otherwise its reason as an error.
    pub fn into_lines(self) -> Result<Vec<String>, RconError> {
        if self.status != 0 {
            let reason = self.detail.filter(|detail| !detail.is_empty()).unwrap_or(self.message);

            return Err(RconError::Rejected(reason));
        }

        Ok(self.result)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RconError {
    #[error("The emulator did not answer: {0}")]
    Unreachable(String),
    #[error("The emulator sent an answer the panel cannot read.")]
    InvalidReply,
    #[error("The emulator refused the command: {0}")]
    Rejected(String),
    #[error("The RCON command `{0}` is not allowed")]
    NotAllowed(String),
}

#[derive(Serialize)]
struct RconRequest<'a> {
    command: &'a str,
    parameters: &'a [&'a str],
    secret: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentCommand {
    pub command: String,
    pub parameters: Vec<String>,
}

pub struct Rcon {
    mode: Mode,
}

enum Mode {
    Plus(RconConfig),
    Fake(FakeRcon),
}

#[singleton]
async fn rcon(config: Section<RconConfig>) -> laravel::Result<Rcon> {
    Ok(Rcon::plus(RconConfig::clone(&config)))
}

impl Rcon {
    pub fn plus(config: RconConfig) -> Self {
        Self {
            mode: Mode::Plus(config),
        }
    }

    /// A client that records commands instead of opening a socket. By default the emulator
    /// answers every command with status 0 and no result lines.
    pub fn fake() -> Self {
        Self {
            mode: Mode::Fake(FakeRcon::default()),
        }
    }

    pub fn returning<I, S>(self, lines: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let lines = lines.into_iter().map(Into::into).collect();

        self.with_fake(|fake| fake.result = lines)
    }

    pub fn rejecting(self, message: &str) -> Self {
        let message = message.to_owned();

        self.with_fake(|fake| fake.rejection = Some(message))
    }

    pub fn unreachable(self) -> Self {
        self.with_fake(|fake| fake.unreachable = true)
    }

    pub async fn is_reachable(&self) -> bool {
        match &self.mode {
            Mode::Plus(config) => connect(config).await.is_ok(),
            Mode::Fake(fake) => !fake.unreachable,
        }
    }

    pub async fn send(&self, command: &str, parameters: &[&str]) -> Result<RconReply, RconError> {
        if !is_allowed(command, parameters) {
            return Err(RconError::NotAllowed(command.to_owned()));
        }

        match &self.mode {
            Mode::Plus(config) => exchange(config, command, parameters).await,
            Mode::Fake(fake) => fake.send(command, parameters),
        }
    }

    pub async fn plugins(&self) -> Result<Vec<Plugin>, RconError> {
        let lines = self.send(PLUGINS_COMMAND, &["list"]).await?.into_lines()?;

        Ok(Plugin::parse_list(&lines))
    }

    /// Switches a plugin on or off and returns the emulator's answer.
    pub async fn toggle_plugin(&self, id: &PluginId, enabled: bool) -> Result<Vec<String>, RconError> {
        let action = if enabled { "enable" } else { "disable" };

        self.send(PLUGINS_COMMAND, &[action, id.as_str()]).await?.into_lines()
    }

    pub async fn plugin_info(&self, id: &PluginId) -> Result<Vec<String>, RconError> {
        self.send(PLUGINS_COMMAND, &["info", id.as_str()]).await?.into_lines()
    }

    /// Makes the emulator read the plugin folder again: a new plugin starts, a replaced one restarts and one whose
    /// files are gone stops.
    pub async fn reload_plugin(&self, id: &PluginId) -> Result<Vec<String>, RconError> {
        self.send(PLUGINS_COMMAND, &["reload", id.as_str()]).await?.into_lines()
    }

    pub async fn reload(&self, reload: &Reload) -> Result<Vec<String>, RconError> {
        self.send(reload.command, &[]).await?.into_lines()
    }

    pub fn sent(&self) -> Vec<SentCommand> {
        self.recorder().sent.lock().unwrap().clone()
    }

    pub fn assert_sent(&self, command: &str, parameters: &[&str]) {
        let expected = SentCommand {
            command: command.to_owned(),
            parameters: parameters.iter().map(|parameter| (*parameter).to_owned()).collect(),
        };
        let sent = self.sent();

        assert!(
            sent.contains(&expected),
            "RCON command {expected:?} was not sent. Sent: {sent:?}"
        );
    }

    pub fn assert_nothing_sent(&self) {
        let sent = self.sent();

        assert!(sent.is_empty(), "RCON commands were sent: {sent:?}");
    }

    fn recorder(&self) -> &FakeRcon {
        match &self.mode {
            Mode::Fake(fake) => fake,
            Mode::Plus(_) => panic!("RCON is not faked"),
        }
    }

    fn with_fake(mut self, change: impl FnOnce(&mut FakeRcon)) -> Self {
        match &mut self.mode {
            Mode::Fake(fake) => change(fake),
            Mode::Plus(_) => panic!("RCON is not faked"),
        }

        self
    }
}

#[derive(Default)]
struct FakeRcon {
    unreachable: bool,
    rejection: Option<String>,
    result: Vec<String>,
    sent: Mutex<Vec<SentCommand>>,
}

impl FakeRcon {
    fn send(&self, command: &str, parameters: &[&str]) -> Result<RconReply, RconError> {
        if self.unreachable {
            return Err(RconError::Unreachable("connection refused".to_owned()));
        }

        self.sent.lock().unwrap().push(SentCommand {
            command: command.to_owned(),
            parameters: parameters.iter().map(|parameter| (*parameter).to_owned()).collect(),
        });

        Ok(match &self.rejection {
            Some(message) => RconReply {
                status: 1,
                message: message.clone(),
                result: Vec::new(),
                detail: None,
            },
            None => RconReply {
                status: 0,
                message: "ok".to_owned(),
                result: self.result.clone(),
                detail: None,
            },
        })
    }
}

/// Only the exact commands the panel sends. `plugins forget` and `plugins restart` are never allowed.
fn is_allowed(command: &str, parameters: &[&str]) -> bool {
    if command == PLUGINS_COMMAND {
        return match parameters {
            ["list"] => true,
            ["info" | "enable" | "disable" | "reload", id] => PluginId::parse(id).is_some(),
            _ => false,
        };
    }

    parameters.is_empty() && RELOADS.iter().any(|reload| reload.command == command)
}

async fn connect(config: &RconConfig) -> Result<TcpStream, RconError> {
    match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((config.host.as_str(), config.port))).await {
        Ok(Ok(stream)) => Ok(stream),
        Ok(Err(error)) => Err(RconError::Unreachable(error.to_string())),
        Err(_) => Err(RconError::Unreachable("the connection timed out".to_owned())),
    }
}

async fn exchange(config: &RconConfig, command: &str, parameters: &[&str]) -> Result<RconReply, RconError> {
    let request = RconRequest {
        command,
        parameters,
        secret: config.secret.as_deref().filter(|secret| !secret.is_empty()),
    };
    let mut payload = serde_json::to_vec(&request).expect("an RCON request is plain JSON");
    payload.push(b'\n');

    let mut stream = connect(config).await?;
    let unreachable = |error: std::io::Error| RconError::Unreachable(error.to_string());
    let send = async {
        stream.write_all(&payload).await?;
        stream.shutdown().await
    };
    match tokio::time::timeout(WRITE_TIMEOUT, send).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(unreachable(error)),
        Err(_) => {
            return Err(RconError::Unreachable(
                "the command could not be sent in time".to_owned(),
            ));
        }
    }

    let mut reply = Vec::new();
    match tokio::time::timeout(
        READ_TIMEOUT,
        (&mut stream).take(MAX_REPLY_BYTES + 1).read_to_end(&mut reply),
    )
    .await
    {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => return Err(unreachable(error)),
        Err(_) => return Err(RconError::Unreachable("no answer in time".to_owned())),
    }

    parse_reply(&reply)
}

/// The emulator answers with exactly one JSON line and then closes the connection.
fn parse_reply(reply: &[u8]) -> Result<RconReply, RconError> {
    if reply.len() as u64 > MAX_REPLY_BYTES {
        return Err(RconError::InvalidReply);
    }

    let end = reply
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or(RconError::InvalidReply)?;
    if !reply[end + 1..].iter().all(u8::is_ascii_whitespace) {
        return Err(RconError::InvalidReply);
    }

    let reply: WireReply = serde_json::from_slice(&reply[..end]).map_err(|_| RconError::InvalidReply)?;

    Ok(RconReply {
        status: reply.status,
        message: reply.message,
        result: reply.result.unwrap_or_default(),
        detail: reply.detail,
    })
}

impl Plugin {
    /// Parses the lines of `plugins list`. Fields are separated by two spaces.
    pub fn parse_list(lines: &[String]) -> Vec<Plugin> {
        lines.iter().filter_map(|line| Self::parse(line)).collect()
    }

    fn parse(line: &str) -> Option<Plugin> {
        let fields: Vec<&str> = line.splitn(4, "  ").map(str::trim).collect();

        match fields.as_slice() {
            [name, "Rejected", detail @ ..] => Some(Plugin {
                id: None,
                name: (*name).to_owned(),
                version: None,
                state: "Rejected".to_owned(),
                detail: detail.join("  "),
                enabled: false,
                can_toggle: false,
                installed: false,
            }),
            [id, version, state, detail @ ..] => Some(Plugin {
                id: Some((*id).to_owned()),
                name: (*id).to_owned(),
                version: Some((*version).to_owned()),
                state: (*state).to_owned(),
                detail: detail.first().copied().unwrap_or_default().to_owned(),
                enabled: !matches!(*state, "Stopped" | "Disabled"),
                can_toggle: true,
                installed: false,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;

    async fn emulator(reply: &'static [u8]) -> (Rcon, JoinHandle<Value>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let rcon = Rcon::plus(RconConfig {
            host: "127.0.0.1".to_owned(),
            port,
            secret: Some("hotel-secret".to_owned()),
        });

        let request = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            socket.read_to_end(&mut request).await.unwrap();
            socket.write_all(reply).await.unwrap();

            assert_eq!(request.last(), Some(&b'\n'), "the request ends with a newline");
            serde_json::from_slice(&request).unwrap()
        });

        (rcon, request)
    }

    #[laravel::test]
    async fn a_command_is_one_json_line_with_the_secret_and_reads_one_json_line_back() {
        let (rcon, request) =
            emulator(b"{\"status\":0,\"message\":\"ok\",\"result\":[\"petshop  1.2.0  Active\"]}\n").await;

        let reply = rcon.send("plugins", &["list"]).await.unwrap();

        assert_eq!(
            request.await.unwrap(),
            json!({ "command": "plugins", "parameters": ["list"], "secret": "hotel-secret" })
        );
        assert_eq!(reply.status, 0);
        assert_eq!(reply.result, ["petshop  1.2.0  Active"]);
        assert_eq!(reply.detail, None);
    }

    #[laravel::test]
    async fn a_reply_that_is_not_one_json_line_is_refused() {
        let (rcon, _request) = emulator(b"{\"status\":0,\"message\":\"ok\"}\n{\"status\":0}\n").await;

        assert!(matches!(
            rcon.send("reload_catalog", &[]).await,
            Err(RconError::InvalidReply)
        ));
    }

    #[laravel::test]
    async fn commands_outside_the_allow_list_are_never_sent() {
        let (rcon, _request) = emulator(b"").await;

        assert!(matches!(
            rcon.send("shutdown", &[]).await,
            Err(RconError::NotAllowed(_))
        ));
    }

    #[laravel::test]
    async fn only_the_plugin_commands_the_panel_uses_are_sent() {
        let rcon = Rcon::fake();

        for parameters in [
            &["forget", "petshop"][..],
            &["restart"],
            &["reload"],
            &["reload", "../petshop"],
            &["info", "Petshop"],
            &["enable", "petshop", "now"],
        ] {
            assert!(
                matches!(rcon.send("plugins", parameters).await, Err(RconError::NotAllowed(_))),
                "{parameters:?}"
            );
        }
        assert!(matches!(
            rcon.send("reload_catalog", &["all"]).await,
            Err(RconError::NotAllowed(_))
        ));
        rcon.assert_nothing_sent();

        rcon.send("plugins", &["reload", "petshop"]).await.unwrap();
        rcon.send("plugins", &["info", "petshop"]).await.unwrap();
        rcon.assert_sent("plugins", &["reload", "petshop"]);
    }

    #[laravel::test]
    async fn a_closed_port_is_not_reachable() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let rcon = Rcon::plus(RconConfig {
            host: "127.0.0.1".to_owned(),
            port,
            secret: None,
        });

        assert!(!rcon.is_reachable().await);
        assert!(matches!(
            rcon.send("reload_catalog", &[]).await,
            Err(RconError::Unreachable(_))
        ));
    }
}
