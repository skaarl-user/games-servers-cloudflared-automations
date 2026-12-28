use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The final configuration of the software.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    /// The daemon.
    pub daemon: Daemon,
    /// The network requests of the software.
    pub network: Network,
    /// The updates of the software.
    pub updates: Updates,
    /// The network add-ons.
    pub addons: Addons,
    /// The game servers. Each server is one feature.
    pub servers: BTreeMap<ServerName, Server>,
}

/// The settings of the module `daemon`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Daemon {
    /// Start the daemon when the user signs in. The default is `false`.
    pub start_with_system: bool,
    /// The quantity of messages in the log. The default is `info`.
    pub log_level: LogLevel,
}

impl Default for Daemon {
    fn default() -> Self {
        Self {
            start_with_system: false,
            log_level: LogLevel::Info,
        }
    }
}

/// The quantity of messages in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LogLevel {
    /// Only errors.
    Error,
    /// Also warnings.
    Warn,
    /// Also normal events.
    Info,
    /// Also details that help to find a defect.
    Debug,
    /// All messages.
    Trace,
}

/// The settings of the module `network`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Network {
    /// The resolver for all requests of the software. The default is `quad9`.
    pub dns: Dns,
}

impl Default for Network {
    fn default() -> Self {
        Self { dns: Dns::Quad9 }
    }
}

/// The resolver for the requests of the software (ADR 0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dns {
    /// Quad9 through HTTPS.
    Quad9,
    /// The resolver of the operating system.
    System,
}

/// The settings of the module `updates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Updates {
    /// The update channel. The default is `stable`.
    pub channel: Channel,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            channel: Channel::Stable,
        }
    }
}

/// A sequence of releases that the updater follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    /// Only stable releases.
    Stable,
    /// Release candidates and stable releases.
    Rc,
}

/// The settings of the module `addons`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Addons {
    /// The add-ons that the user selected. The default is only `cloudflared`.
    pub selected: BTreeSet<AddOn>,
}

impl Default for Addons {
    fn default() -> Self {
        Self {
            selected: BTreeSet::from([AddOn::Cloudflared]),
        }
    }
}

/// A network add-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddOn {
    /// Cloudflare Tunnel.
    Cloudflared,
    /// The private network of Tailscale.
    Tailscale,
    /// Automatic port forwarding rules.
    Upnp,
    /// Instructions for port forwarding rules.
    PortForwarding,
    /// Instructions for a DMZ.
    Dmz,
}

/// The settings of one game server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Server {
    /// The game. This value has no default.
    pub game: GameId,
    /// The computers that can connect to the port of the daemon. The default is `this-computer`.
    pub access: Access,
    /// The maximum memory of the game server in MiB. The default is 2048.
    pub memory_mib: MemoryMib,
}

/// The computers that can connect to a game server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// Only this computer. An add-on on this computer can also connect.
    ThisComputer,
    /// All computers in the local network.
    LocalNetwork,
}

/// The name of a game server.
///
/// Directories of the game server use this name. Thus, only a safe file name is permitted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ServerName(String);

impl ServerName {
    const MAX_LENGTH: usize = 32;

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ServerName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.len() > Self::MAX_LENGTH || !is_identifier(&name) {
            Err(format!(
                "`{name}` is not a permitted server name. Use a maximum of {} characters: \
                 `a` to `z`, `0` to `9`, and hyphens between them",
                Self::MAX_LENGTH
            ))
        } else if is_windows_device(&name) {
            Err(format!(
                "`{name}` is not a permitted server name, because Windows uses it for a device"
            ))
        } else {
            Ok(Self(name))
        }
    }
}

impl From<ServerName> for String {
    fn from(name: ServerName) -> Self {
        name.0
    }
}

/// The identifier of a game definition, for example `minecraft-java`.
///
/// The core does not know the list of games. The daemon examines if the game exists.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GameId(String);

impl GameId {
    /// The identifier as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for GameId {
    type Error = String;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        if is_identifier(&id) {
            Ok(Self(id))
        } else {
            Err(format!(
                "`{id}` is not a permitted game identifier. \
                 Use `a` to `z`, `0` to `9`, and hyphens between them"
            ))
        }
    }
}

impl From<GameId> for String {
    fn from(id: GameId) -> Self {
        id.0
    }
}

/// The maximum memory of a game server in MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct MemoryMib(u32);

impl MemoryMib {
    const DEFAULT: Self = Self(2048);
    const MIN: u32 = 512;
    const MAX: u32 = 1_048_576;

    /// The number of MiB.
    #[must_use]
    pub fn get(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for MemoryMib {
    type Error = String;

    fn try_from(mib: u32) -> Result<Self, Self::Error> {
        if (Self::MIN..=Self::MAX).contains(&mib) {
            Ok(Self(mib))
        } else {
            Err(format!(
                "{mib} is out of range. Use a number from {} to {}",
                Self::MIN,
                Self::MAX
            ))
        }
    }
}

impl From<MemoryMib> for u32 {
    fn from(memory: MemoryMib) -> Self {
        memory.0
    }
}

/// The configuration before [`complete`] examines the values that have no default.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct PartialConfig {
    daemon: Daemon,
    network: Network,
    updates: Updates,
    addons: Addons,
    servers: BTreeMap<ServerName, PartialServer>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct PartialServer {
    game: Option<GameId>,
    access: Access,
    memory_mib: MemoryMib,
}

impl Default for PartialServer {
    fn default() -> Self {
        Self {
            game: None,
            access: Access::ThisComputer,
            memory_mib: MemoryMib::DEFAULT,
        }
    }
}

/// Makes the final configuration, or lists the keys of the missing values.
pub(crate) fn complete(partial: PartialConfig) -> Result<Config, Vec<[String; 3]>> {
    let mut missing = Vec::new();
    let mut servers = BTreeMap::new();
    for (name, server) in partial.servers {
        match server.game {
            Some(game) => {
                servers.insert(
                    name,
                    Server {
                        game,
                        access: server.access,
                        memory_mib: server.memory_mib,
                    },
                );
            }
            None => missing.push(["servers".to_owned(), name.into(), "game".to_owned()]),
        }
    }
    if missing.is_empty() {
        Ok(Config {
            daemon: partial.daemon,
            network: partial.network,
            updates: partial.updates,
            addons: partial.addons,
            servers,
        })
    } else {
        Err(missing)
    }
}

fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && !text.ends_with('-')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_windows_device(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|device| {
            name.strip_prefix(device)
                .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_name_is_a_safe_file_name() {
        for name in ["survival", "a", "world-2", "com10", "console"] {
            assert!(ServerName::try_from(name.to_owned()).is_ok(), "{name}");
        }
        for name in [
            "",
            "-a",
            "a-",
            "Survival",
            "my world",
            "a/b",
            "a\\b",
            "..",
            "a.b",
            "é",
            "con",
            "nul",
            "com1",
            "lpt0",
            "a23456789012345678901234567890123",
        ] {
            assert!(ServerName::try_from(name.to_owned()).is_err(), "{name}");
        }
    }

    #[test]
    fn the_memory_has_limits() {
        for mib in [512, 1_048_576] {
            assert_eq!(MemoryMib::try_from(mib).unwrap().get(), mib);
        }
        for mib in [0, 511, 1_048_577] {
            assert!(MemoryMib::try_from(mib).is_err(), "{mib}");
        }
    }
}
