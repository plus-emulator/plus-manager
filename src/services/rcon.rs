use std::sync::Mutex;

use laravel::config::Section;
use laravel::container::singleton;
use serde::Serialize;

use crate::config::emulator::RconConfig;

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plugin {
    pub id: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub state: String,
    pub detail: String,
    pub enabled: bool,
    pub can_toggle: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RconReply {
    pub status: i64,
    pub message: String,
    pub result: Vec<String>,
    pub detail: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum RconError {
    #[error("The emulator did not answer: {0}")]
    Unreachable(String),
    #[error("The RCON command `{0}` is not allowed")]
    NotAllowed(String),
    #[error("RCON is not implemented yet")]
    NotImplemented,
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
            Mode::Plus(_) => false,
            Mode::Fake(fake) => !fake.unreachable,
        }
    }

    pub async fn send(&self, command: &str, parameters: &[&str]) -> Result<RconReply, RconError> {
        match &self.mode {
            Mode::Plus(config) => {
                let _ = (config, command, parameters);

                Err(RconError::NotImplemented)
            }
            Mode::Fake(fake) => fake.send(command, parameters),
        }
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
