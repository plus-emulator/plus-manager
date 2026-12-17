use std::net::IpAddr;

use laravel::Enum;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::process::Process;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::config::server::{FirewallConfig, SystemHelperConfig};
use crate::services::system_helper::{DEFAULT_RULE_NAME, HelperClient, Request};

const KEEP_OPEN_COMMENT: &str = "Kept open by Plus Manager";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallStatus {
    pub active: bool,
    pub incoming: Option<String>,
    pub outgoing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    pub spec: String,
    pub action: RuleAction,
    pub port: Option<String>,
    pub protocol: String,
    pub from: String,
    pub comment: Option<String>,
    pub protected: bool,
    #[serde(skip)]
    pub outgoing: bool,
    #[serde(skip)]
    pub to: Option<String>,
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

    fn blocks(self) -> bool {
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
pub enum FirewallError {
    #[error("FIREWALL_PROTECTED_PORTS must be empty or a comma-separated list of ports from 1 to 65535.")]
    InvalidProtectedPorts,
    #[error("Port {0} must stay open, so nobody is locked out. Block one address instead.")]
    ProtectedPort(u16),
    #[error("{0}")]
    Operation(String),
}

enum Backend {
    Ufw(Option<Vec<String>>),
    Windows(HelperClient),
}

#[derive(Deserialize)]
struct WindowsRule {
    name: String,
    action: String,
    direction: String,
    protocol: String,
    ports: Vec<String>,
    remote: Vec<String>,
    comment: Option<String>,
}

pub struct Firewall {
    backend: Backend,
    protected_ports: Option<Vec<u16>>,
    changes: Mutex<()>,
}

#[singleton]
async fn firewall(config: Section<FirewallConfig>, helper: Section<SystemHelperConfig>) -> laravel::Result<Firewall> {
    let config = FirewallConfig::clone(&config);
    Ok(match helper.client() {
        Some(helper) => Firewall::with_helper(config, helper),
        None => Firewall::new(config),
    })
}

impl Firewall {
    pub fn new(config: FirewallConfig) -> Self {
        let command = super::command_args(config.command.as_deref());
        Self::on(Backend::Ufw(command), &config)
    }

    pub fn with_helper(config: FirewallConfig, helper: HelperClient) -> Self {
        Self::on(Backend::Windows(helper), &config)
    }

    fn on(backend: Backend, config: &FirewallConfig) -> Self {
        let protected_ports = if config.protected_ports.is_empty() {
            Some(Vec::new())
        } else {
            config
                .protected_ports
                .split(',')
                .map(|port| parse_port(port.trim()))
                .collect()
        };

        Self {
            backend,
            protected_ports,
            changes: Mutex::new(()),
        }
    }

    pub fn configured(&self) -> bool {
        match &self.backend {
            Backend::Ufw(command) => command.is_some(),
            Backend::Windows(_) => true,
        }
    }

    pub fn windows(&self) -> bool {
        matches!(self.backend, Backend::Windows(_))
    }

    pub fn protected_ports(&self) -> &[u16] {
        self.protected_ports.as_deref().unwrap_or_default()
    }

    pub async fn status(&self) -> Result<FirewallStatus, FirewallError> {
        match &self.backend {
            Backend::Ufw(_) => Ok(parse_status(&self.ufw(["status", "verbose"]).await?)),
            Backend::Windows(helper) => self.ask(helper, &Request::FirewallStatus).await,
        }
    }

    pub async fn rules(&self) -> Result<Vec<Rule>, FirewallError> {
        let mut rules: Vec<Rule> = match &self.backend {
            Backend::Ufw(_) => self
                .ufw(["show", "added"])
                .await?
                .lines()
                .filter_map(|line| parse_rule(line.strip_prefix("ufw ")?))
                .collect(),
            Backend::Windows(helper) => self
                .ask::<Vec<WindowsRule>>(helper, &Request::FirewallRules)
                .await?
                .into_iter()
                .map(WindowsRule::into_rule)
                .collect(),
        };

        for index in 0..rules.len() {
            let mut without = rules.clone();
            without.remove(index);
            rules[index].protected = self
                .protected_ports()
                .iter()
                .any(|port| keeps_open(&rules, *port) && !keeps_open(&without, *port));
        }

        Ok(rules)
    }

    pub async fn listening(&self, rules: &[Rule]) -> Vec<ListeningPort> {
        let process = match self.backend {
            Backend::Ufw(_) => Process::new(["ss", "-H", "-ltnu"]).timeout(5.seconds()),
            Backend::Windows(_) => super::system_helper::powershell_process(WINDOWS_LISTENING).timeout(15.seconds()),
        };
        let result = process.run().await;
        let output = match result {
            Ok(result) => result.output().into_owned(),
            Err(error) => {
                tracing::warn!(%error, "could not list the listening ports");

                return Vec::new();
            }
        };
        let listening = match self.backend {
            Backend::Ufw(_) => parse_listening(&output),
            Backend::Windows(_) => parse_windows_listening(&output),
        };

        let mut ports: Vec<ListeningPort> = Vec::new();
        for (port, protocol, address) in listening {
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

    fn blocks_protected_port(&self, rule: &NewRule) -> Option<u16> {
        let broad = rule.from.as_deref().is_none_or(broad_source);
        if !rule.action.blocks() || rule.protocol == Protocol::Udp || !broad {
            return None;
        }

        self.protected_ports()
            .iter()
            .copied()
            .find(|port| port_covers(&rule.port, *port))
    }

    pub async fn add(&self, rule: &NewRule) -> Result<String, FirewallError> {
        let _changing = self.changes.lock().await;
        if let Some(port) = self.blocks_protected_port(rule) {
            return Err(FirewallError::ProtectedPort(port));
        }
        if let Backend::Windows(helper) = &self.backend {
            return self.add_windows_rule(helper, rule).await;
        }
        let arguments = rule.arguments();
        let position = rule.action.blocks().then_some("prepend");
        self.ufw(position.into_iter().chain(arguments.iter().map(String::as_str)))
            .await?;

        Ok(join(&arguments))
    }

    async fn add_windows_rule(&self, helper: &HelperClient, rule: &NewRule) -> Result<String, FirewallError> {
        let protocols = match rule.protocol {
            Protocol::Any => vec![Protocol::Tcp, Protocol::Udp],
            protocol => vec![protocol],
        };
        let mut names = Vec::new();
        for protocol in protocols {
            let request = Request::FirewallAdd {
                action: rule.action,
                protocol,
                port: rule.port.clone(),
                from: rule.from.clone(),
                comment: rule.comment.clone(),
            };
            let added: AddedRule = self.ask(helper, &request).await?;
            names.push(added.name);
        }

        Ok(names.join(","))
    }

    async fn ask<T: serde::de::DeserializeOwned>(
        &self,
        helper: &HelperClient,
        request: &Request,
    ) -> Result<T, FirewallError> {
        if self.protected_ports.is_none() {
            return Err(FirewallError::InvalidProtectedPorts);
        }
        helper.send(request).await.map_err(FirewallError::Operation)
    }

    pub async fn delete(&self, spec: &str) -> Result<(), FirewallError> {
        let _changing = self.changes.lock().await;
        let rules = self.rules().await?;
        let rule = rules.iter().find(|rule| rule.spec == spec).ok_or_else(|| {
            FirewallError::Operation("This rule does not exist any more. Reload the page.".to_owned())
        })?;
        if rule.protected {
            return Err(FirewallError::Operation(
                "This rule keeps a protected port open. Add another rule for that port first.".to_owned(),
            ));
        }

        if let Backend::Windows(helper) = &self.backend {
            let request = Request::FirewallDelete {
                name: rule.spec.clone(),
            };
            return self.ask::<serde_json::Value>(helper, &request).await.map(|_| ());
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
        for port in self.protected_ports() {
            if keeps_open(&rules, *port) {
                continue;
            }
            match &self.backend {
                Backend::Ufw(_) => {
                    let port = format!("{port}/tcp");
                    self.ufw(["prepend", "allow", port.as_str(), "comment", KEEP_OPEN_COMMENT])
                        .await?;
                }
                Backend::Windows(helper) => {
                    let keep_open = NewRule {
                        action: RuleAction::Allow,
                        port: port.to_string(),
                        protocol: Protocol::Tcp,
                        from: None,
                        comment: Some(KEEP_OPEN_COMMENT.to_owned()),
                    };
                    self.add_windows_rule(helper, &keep_open).await?;
                }
            }
        }

        match &self.backend {
            Backend::Ufw(_) => self.ufw(["--force", "enable"]).await.map(|_| ()),
            Backend::Windows(helper) => self
                .ask::<serde_json::Value>(helper, &Request::FirewallEnable)
                .await
                .map(|_| ()),
        }
    }

    pub async fn disable(&self) -> Result<(), FirewallError> {
        if self.windows() {
            return Err(FirewallError::Operation(
                "Plus Manager keeps Windows Firewall on. Delete the rules you do not need instead.".to_owned(),
            ));
        }
        let _changing = self.changes.lock().await;
        self.ufw(["disable"]).await.map(|_| ())
    }

    async fn ufw<'a>(&self, arguments: impl IntoIterator<Item = &'a str>) -> Result<String, FirewallError> {
        if self.protected_ports.is_none() {
            return Err(FirewallError::InvalidProtectedPorts);
        }
        let Backend::Ufw(Some(command)) = &self.backend else {
            return Err(FirewallError::Operation("No firewall command is set.".to_owned()));
        };
        let words: Vec<String> = command
            .iter()
            .cloned()
            .chain(arguments.into_iter().map(str::to_owned))
            .collect();

        let result = Process::new(words)
            .timeout(30.seconds())
            .run()
            .await
            .map_err(|error| FirewallError::Operation(format!("The firewall command could not run: {error}")))?;

        if result.successful() {
            return Ok(result.output().into_owned());
        }

        Err(FirewallError::Operation(super::command_failure(
            &result.error_output(),
            "The firewall command failed.".to_owned(),
        )))
    }
}

impl Rule {
    pub fn opens(&self, port: u16) -> bool {
        self.allows(port, "tcp") && self.from == "Anywhere" && self.to.is_none() && self.interface.is_none()
    }

    pub fn closes(&self, port: u16) -> bool {
        self.action.blocks()
            && self.incoming_over("tcp")
            && self
                .port
                .as_deref()
                .is_none_or(|ports| names_app(ports) || port_covers(ports, port))
            && self.to.is_none()
            && (self.from == "Anywhere" || broad_source(&self.from))
    }

    fn allows(&self, port: u16, protocol: &str) -> bool {
        matches!(self.action, RuleAction::Allow | RuleAction::Limit) && self.covers(port, protocol)
    }

    fn covers(&self, port: u16, protocol: &str) -> bool {
        self.incoming_over(protocol) && self.port.as_deref().is_some_and(|ports| port_covers(ports, port))
    }

    fn incoming_over(&self, protocol: &str) -> bool {
        !self.outgoing && (self.protocol == "any" || self.protocol == protocol)
    }
}

pub fn keeps_open(rules: &[Rule], port: u16) -> bool {
    rules
        .iter()
        .find(|rule| rule.opens(port) || rule.closes(port))
        .is_some_and(|rule| rule.opens(port))
}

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

fn names_app(ports: &str) -> bool {
    !ports.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | ':'))
}

pub fn port_covers(ports: &str, port: u16) -> bool {
    ports.split(',').any(|part| match part.split_once(':') {
        Some((low, high)) => match (low.parse::<u16>(), high.parse::<u16>()) {
            (Ok(low), Ok(high)) => (low..=high).contains(&port),
            _ => false,
        },
        None => part.parse::<u16>() == Ok(port),
    })
}

fn parse_port(text: &str) -> Option<u16> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>().ok().filter(|port| *port > 0)
}

pub fn valid_ports(ports: &str) -> bool {
    ports.split(',').all(|part| match part.split_once(':') {
        Some((low, high)) => parse_port(low)
            .zip(parse_port(high))
            .is_some_and(|(low, high)| low < high),
        None => parse_port(part).is_some(),
    })
}

pub fn is_range(ports: &str) -> bool {
    ports.contains(':') || ports.contains(',')
}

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
    let action = match words.first()?.as_str() {
        "allow" => RuleAction::Allow,
        "deny" => RuleAction::Deny,
        "reject" => RuleAction::Reject,
        "limit" => RuleAction::Limit,
        _ => return None,
    };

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

#[derive(Deserialize)]
struct AddedRule {
    name: String,
}

impl WindowsRule {
    fn into_rule(self) -> Rule {
        let ports: Vec<String> = self
            .ports
            .iter()
            .filter(|port| !port.eq_ignore_ascii_case("any"))
            .map(|port| port.replace('-', ":"))
            .collect();
        let remote: Vec<String> = self
            .remote
            .iter()
            .filter(|address| !address.eq_ignore_ascii_case("any"))
            .map(|address| prefix_notation(address))
            .collect();
        let protocol = match self.protocol.to_ascii_lowercase().as_str() {
            protocol @ ("tcp" | "udp") => protocol.to_owned(),
            _ => "any".to_owned(),
        };

        Rule {
            spec: self.name,
            action: if self.action == "Block" {
                RuleAction::Deny
            } else {
                RuleAction::Allow
            },
            port: (!ports.is_empty()).then(|| ports.join(",")),
            protocol,
            from: if remote.is_empty() {
                "Anywhere".to_owned()
            } else {
                remote.join(",")
            },
            comment: self.comment.filter(|comment| comment != DEFAULT_RULE_NAME),
            protected: false,
            outgoing: self.direction == "Outbound",
            to: None,
            interface: None,
        }
    }
}

fn prefix_notation(address: &str) -> String {
    let Some((network, mask)) = address.split_once('/') else {
        return address.to_owned();
    };
    match mask.parse::<std::net::Ipv4Addr>() {
        Ok(mask) => format!("{network}/{}", u32::from(mask).count_ones()),
        Err(_) => address.to_owned(),
    }
}

const WINDOWS_LISTENING: &str = r#"
Get-NetTCPConnection -State Listen | ForEach-Object { "tcp $($_.LocalAddress) $($_.LocalPort)" }
Get-NetUDPEndpoint | ForEach-Object { "udp $($_.LocalAddress) $($_.LocalPort)" }
"#;

fn parse_windows_listening(output: &str) -> Vec<(u16, String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (protocol, address, port) = (words.next()?, words.next()?, words.next()?);
            if address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
                return None;
            }
            Some((port.parse().ok()?, protocol.to_owned(), address.to_owned()))
        })
        .collect()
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
