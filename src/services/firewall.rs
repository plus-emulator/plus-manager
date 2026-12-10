use std::net::IpAddr;

use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::config::server::FirewallConfig;

const KEEP_OPEN_COMMENT: &str = "Kept open by Plus Manager";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FirewallStatus {
    pub active: bool,
    pub incoming: Option<String>,
    pub outgoing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    pub spec: String,
    pub action: String,
    pub port: Option<String>,
    pub protocol: String,
    pub from: String,
    pub comment: Option<String>,
    /// Deleting this rule would close a protected port.
    pub protected: bool,
    #[serde(skip)]
    pub outgoing: bool,
    /// The host address the rule applies to, when it is not every address.
    #[serde(skip)]
    pub to: Option<String>,
    /// The network interface the rule is limited to.
    #[serde(skip)]
    pub interface: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListeningPort {
    pub port: u16,
    pub protocol: String,
    pub address: String,
    pub allowed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Allow,
    Deny,
    Reject,
    Limit,
}

impl RuleAction {
    fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Reject => "reject",
            Self::Limit => "limit",
        }
    }

    pub fn blocks(self) -> bool {
        matches!(self, Self::Deny | Self::Reject)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
    Any,
}

impl Protocol {
    fn word(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
            Self::Any => "any",
        }
    }
}

pub struct NewRule {
    pub action: RuleAction,
    pub port: String,
    pub protocol: Protocol,
    pub from: Option<String>,
    pub comment: Option<String>,
}

impl NewRule {
    pub fn arguments(&self) -> Vec<String> {
        let mut words = vec![self.action.word().to_owned()];
        if self.protocol != Protocol::Any {
            words.extend(["proto".to_owned(), self.protocol.word().to_owned()]);
        }
        words.extend([
            "from".to_owned(),
            self.from.clone().unwrap_or_else(|| "any".to_owned()),
            "to".to_owned(),
            "any".to_owned(),
            "port".to_owned(),
            self.port.clone(),
        ]);
        if let Some(comment) = &self.comment {
            words.extend(["comment".to_owned(), comment.clone()]);
        }

        words
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct FirewallError(pub String);

/// Runs `ufw` through `laravel::process`, so tests fake it with `process::fake()`.
pub struct Firewall {
    command: Option<Vec<String>>,
    protected_ports: Vec<u16>,
    changes: Mutex<()>,
}

#[singleton]
async fn firewall(config: Section<FirewallConfig>) -> laravel::Result<Firewall> {
    Ok(Firewall::new(FirewallConfig::clone(&config)))
}

impl Firewall {
    pub fn new(config: FirewallConfig) -> Self {
        let command = config
            .command
            .map(|command| command.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
            .filter(|command| !command.is_empty());
        let protected_ports = config
            .protected_ports
            .split(',')
            .filter_map(|port| port.trim().parse().ok())
            .filter(|port| *port > 0)
            .collect();

        Self {
            command,
            protected_ports,
            changes: Mutex::new(()),
        }
    }

    pub fn configured(&self) -> bool {
        self.command.is_some()
    }

    pub fn protected_ports(&self) -> &[u16] {
        &self.protected_ports
    }

    pub async fn status(&self) -> Result<FirewallStatus, FirewallError> {
        Ok(parse_status(&self.ufw(["status", "verbose"]).await?))
    }

    pub async fn rules(&self) -> Result<Vec<Rule>, FirewallError> {
        let mut rules: Vec<Rule> = self
            .ufw(["show", "added"])
            .await?
            .lines()
            .filter_map(|line| parse_rule(line.strip_prefix("ufw ")?))
            .collect();

        for index in 0..rules.len() {
            let mut without = rules.clone();
            without.remove(index);
            rules[index].protected = self
                .protected_ports
                .iter()
                .any(|port| keeps_open(&rules, *port) && !keeps_open(&without, *port));
        }

        Ok(rules)
    }

    pub async fn listening(&self, rules: &[Rule]) -> Vec<ListeningPort> {
        let result = Process::new(["ss", "-H", "-ltnu"]).timeout(5.seconds()).run().await;
        let output = match result {
            Ok(result) => result.output().into_owned(),
            Err(error) => {
                tracing::warn!(%error, "could not list the listening ports");

                return Vec::new();
            }
        };

        let mut ports: Vec<ListeningPort> = Vec::new();
        for (port, protocol, address) in parse_listening(&output) {
            if ports
                .iter()
                .any(|other| other.port == port && other.protocol == protocol)
            {
                continue;
            }
            let allowed = rules.iter().any(|rule| rule.allows(port, &protocol));
            ports.push(ListeningPort {
                port,
                protocol,
                address,
                allowed,
            });
        }
        ports.sort_by(|a, b| (a.port, &a.protocol).cmp(&(b.port, &b.protocol)));

        ports
    }

    pub fn blocks_protected_port(&self, rule: &NewRule) -> Option<u16> {
        let broad = rule.from.as_deref().is_none_or(broad_source);
        if !rule.action.blocks() || rule.protocol == Protocol::Udp || !broad {
            return None;
        }

        self.protected_ports
            .iter()
            .copied()
            .find(|port| port_covers(&rule.port, *port))
    }

    /// A block rule goes in front of the allow rules, because ufw uses the first rule that matches.
    /// Returns the rule without `prepend`, as `ufw show added` lists it.
    pub async fn add(&self, rule: &NewRule) -> Result<String, FirewallError> {
        let _changing = self.changes.lock().await;
        let arguments = rule.arguments();
        let position = rule.action.blocks().then_some("prepend");
        self.ufw(position.into_iter().chain(arguments.iter().map(String::as_str)))
            .await?;

        Ok(join(&arguments))
    }

    pub async fn delete(&self, spec: &str) -> Result<(), FirewallError> {
        let _changing = self.changes.lock().await;
        let rules = self.rules().await?;
        let rule = rules
            .iter()
            .find(|rule| rule.spec == spec)
            .ok_or_else(|| FirewallError("This rule does not exist any more. Reload the page.".to_owned()))?;
        if rule.protected {
            return Err(FirewallError(
                "This rule keeps a protected port open. Add another rule for that port first.".to_owned(),
            ));
        }

        let mut words = shlex::split(&rule.spec).unwrap_or_default();
        if let Some(index) = words.iter().position(|word| word == "comment") {
            words.truncate(index);
        }

        self.ufw(std::iter::once("delete").chain(words.iter().map(String::as_str)))
            .await
            .map(|_| ())
    }

    pub async fn enable(&self) -> Result<(), FirewallError> {
        let _changing = self.changes.lock().await;
        let rules = self.rules().await?;
        for port in &self.protected_ports {
            if !keeps_open(&rules, *port) {
                let port = format!("{port}/tcp");
                self.ufw(["prepend", "allow", port.as_str(), "comment", KEEP_OPEN_COMMENT])
                    .await?;
            }
        }

        self.ufw(["--force", "enable"]).await.map(|_| ())
    }

    pub async fn disable(&self) -> Result<(), FirewallError> {
        let _changing = self.changes.lock().await;
        self.ufw(["disable"]).await.map(|_| ())
    }

    async fn ufw<'a>(&self, arguments: impl IntoIterator<Item = &'a str>) -> Result<String, FirewallError> {
        let command = self
            .command
            .as_ref()
            .ok_or_else(|| FirewallError("No firewall command is set.".to_owned()))?;
        let words: Vec<String> = command
            .iter()
            .cloned()
            .chain(arguments.into_iter().map(str::to_owned))
            .collect();

        let result = Process::new(words)
            .timeout(30.seconds())
            .run()
            .await
            .map_err(|error| FirewallError(format!("The firewall command could not run: {error}")))?;

        if result.successful() {
            return Ok(result.output().into_owned());
        }

        let output = result.error_output();
        let output = output.trim();
        Err(FirewallError(if output.is_empty() {
            "The firewall command failed.".to_owned()
        } else {
            output.to_owned()
        }))
    }
}

impl Rule {
    /// Lets everyone reach `port` over TCP.
    pub fn opens(&self, port: u16) -> bool {
        self.allows(port, "tcp") && self.from == "Anywhere" && self.to.is_none() && self.interface.is_none()
    }

    /// Blocks `port` over TCP for everyone or for a large network. A rule without a port, or with an app
    /// profile whose ports the panel cannot see, may block every port.
    pub fn closes(&self, port: u16) -> bool {
        matches!(self.action.as_str(), "deny" | "reject")
            && self.incoming_over("tcp")
            && self
                .port
                .as_deref()
                .is_none_or(|ports| names_app(ports) || port_covers(ports, port))
            && self.to.is_none()
            && (self.from == "Anywhere" || broad_source(&self.from))
    }

    /// Ignores the source, so a port open to one network still counts as allowed.
    fn allows(&self, port: u16, protocol: &str) -> bool {
        matches!(self.action.as_str(), "allow" | "limit") && self.covers(port, protocol)
    }

    fn covers(&self, port: u16, protocol: &str) -> bool {
        self.incoming_over(protocol) && self.port.as_deref().is_some_and(|ports| port_covers(ports, port))
    }

    fn incoming_over(&self, protocol: &str) -> bool {
        !self.outgoing && (self.protocol == "any" || self.protocol == protocol)
    }
}

/// ufw uses the first rule that matches, so the first rule that opens or closes `port` decides.
pub fn keeps_open(rules: &[Rule], port: u16) -> bool {
    rules
        .iter()
        .find(|rule| rule.opens(port) || rule.closes(port))
        .is_some_and(|rule| rule.opens(port))
}

/// A network larger than a /8 for IPv4 or a /16 for IPv6, such as `0.0.0.0/0`. A bare address is never broad.
fn broad_source(source: &str) -> bool {
    let Some((address, prefix)) = source.split_once('/') else {
        return false;
    };
    let (Ok(address), Ok(prefix)) = (address.parse::<IpAddr>(), prefix.parse::<u8>()) else {
        return false;
    };

    prefix < if address.is_ipv4() { 8 } else { 16 }
}

fn join(words: &[String]) -> String {
    shlex::try_join(words.iter().map(String::as_str)).unwrap_or_else(|_| words.join(" "))
}

/// ufw takes an app profile, such as `OpenSSH`, where a port can go.
fn names_app(ports: &str) -> bool {
    !ports.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | ':'))
}

/// `22`, `6000:6007` and `80,443` all name ports.
pub fn port_covers(ports: &str, port: u16) -> bool {
    ports.split(',').any(|part| match part.split_once(':') {
        Some((low, high)) => match (low.parse::<u16>(), high.parse::<u16>()) {
            (Ok(low), Ok(high)) => (low..=high).contains(&port),
            _ => false,
        },
        None => part.parse::<u16>() == Ok(port),
    })
}

/// A port, a port list or a range, each port from 1 to 65535.
pub fn valid_ports(ports: &str) -> bool {
    !ports.is_empty()
        && ports.split(',').all(|part| {
            let number = |text: &str| {
                !text.is_empty()
                    && text.chars().all(|c| c.is_ascii_digit())
                    && text.parse::<u16>().is_ok_and(|port| port > 0)
            };
            match part.split_once(':') {
                Some((low, high)) => number(low) && number(high) && low.parse::<u16>().ok() < high.parse::<u16>().ok(),
                None => number(part),
            }
        })
}

pub fn is_range(ports: &str) -> bool {
    ports.contains(':') || ports.contains(',')
}

/// An IP address or a network in CIDR form.
pub fn valid_source(source: &str) -> bool {
    let (address, prefix) = match source.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (source, None),
    };
    let Ok(address) = address.parse::<IpAddr>() else {
        return false;
    };
    let limit = if address.is_ipv4() { 32 } else { 128 };

    prefix.is_none_or(|prefix| {
        prefix.chars().all(|c| c.is_ascii_digit()) && prefix.parse::<u8>().is_ok_and(|bits| bits <= limit)
    })
}

pub fn valid_comment(comment: &str) -> bool {
    (1..=60).contains(&comment.chars().count())
        && comment.starts_with(|c: char| c.is_ascii_alphanumeric())
        && comment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | ':' | '(' | ')' | '/'))
}

fn parse_status(output: &str) -> FirewallStatus {
    let active = output
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("Status: active"));
    let defaults = output.lines().find_map(|line| line.strip_prefix("Default:"));
    let policy = |direction: &str| {
        defaults.and_then(|defaults| {
            defaults.split(',').find_map(|part| {
                let part = part.trim();
                let (policy, rest) = part.split_once(' ')?;
                (rest.trim() == format!("({direction})")).then(|| policy.to_owned())
            })
        })
    };

    FirewallStatus {
        active,
        incoming: policy("incoming"),
        outgoing: policy("outgoing"),
    }
}

pub fn parse_rule(spec: &str) -> Option<Rule> {
    let words = shlex::split(spec)?;
    let action = words.first()?.clone();
    if !matches!(action.as_str(), "allow" | "deny" | "reject" | "limit") {
        return None;
    }

    let mut rule = Rule {
        spec: spec.to_owned(),
        action,
        port: None,
        protocol: "any".to_owned(),
        from: "Anywhere".to_owned(),
        comment: None,
        protected: false,
        outgoing: false,
        to: None,
        interface: None,
    };
    let mut after_from = false;
    let mut words = words.iter().skip(1).peekable();
    let mut simple = true;

    while let Some(word) = words.next() {
        match word.as_str() {
            "out" => rule.outgoing = true,
            "in" | "log" | "log-all" => {}
            "on" => rule.interface = words.next().cloned(),
            "proto" => {
                simple = false;
                if let Some(protocol) = words.next() {
                    rule.protocol = protocol.clone();
                }
            }
            "from" => {
                simple = false;
                after_from = true;
                if let Some(from) = words.next()
                    && from != "any"
                {
                    rule.from = from.clone();
                }
            }
            "to" => {
                simple = false;
                after_from = false;
                if let Some(to) = words.next()
                    && to != "any"
                {
                    rule.to = Some(to.clone());
                }
            }
            "port" => {
                let port = words.next();
                if !after_from {
                    rule.port = port.cloned();
                }
            }
            "comment" => rule.comment = words.next().cloned(),
            other if simple && rule.port.is_none() => match other.split_once('/') {
                Some((port, protocol)) => {
                    rule.port = Some(port.to_owned());
                    rule.protocol = protocol.to_owned();
                }
                None => rule.port = Some(other.to_owned()),
            },
            _ => {}
        }
    }

    Some(rule)
}

fn parse_listening(output: &str) -> Vec<(u16, String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let (protocol, local) = (*words.first()?, *words.get(4)?);
            let (address, port) = local.rsplit_once(':')?;
            let address = address.trim_start_matches('[').trim_end_matches(']');

            let loopback = address.contains("%lo") || address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
            if loopback || !matches!(protocol, "tcp" | "udp") {
                return None;
            }

            Some((port.parse().ok()?, protocol.to_owned(), address.to_owned()))
        })
        .collect()
}
