use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{Deserialize, Serialize};
use toml::Value;

use crate::game::GameDefinition;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// The memory for the game in MiB. The default is 2048.
    pub memory_mib: MemoryMib,
    /// The port for the players. The default is the normal port of the game.
    pub port: PlayerPort,
    /// The settings that the game definition offers. All of them have a value.
    pub settings: BTreeMap<SettingId, SettingValue>,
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

/// The port of the daemon for the players of one game server.
///
/// Linux permits a port below 1024 only to an administrator. Thus, the software does not use these ports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct PlayerPort(u16);

impl PlayerPort {
    const MIN: u16 = 1024;

    /// The port number.
    #[must_use]
    pub fn get(self) -> u16 {
        self.0
    }

    /// The first port from this one that is not in `used`. `None` if all ports are in the list.
    ///
    /// ```
    /// use gsm_core::config::PlayerPort;
    ///
    /// let port = |number| PlayerPort::try_from(number).unwrap();
    /// let used = [port(25565), port(25566)].into();
    /// assert_eq!(port(25565).first_free(&used), Some(port(25567)));
    /// assert_eq!(port(7777).first_free(&used), Some(port(7777)));
    /// ```
    #[must_use]
    pub fn first_free(self, used: &BTreeSet<Self>) -> Option<Self> {
        (self.0..=u16::MAX)
            .map(Self)
            .find(|port| !used.contains(port))
    }
}

impl TryFrom<u16> for PlayerPort {
    type Error = String;

    fn try_from(port: u16) -> Result<Self, Self::Error> {
        if port >= Self::MIN {
            Ok(Self(port))
        } else {
            Err(format!(
                "{port} is not a permitted port. Use a number from {} to {}",
                Self::MIN,
                u16::MAX
            ))
        }
    }
}

impl From<PlayerPort> for u16 {
    fn from(port: PlayerPort) -> Self {
        port.0
    }
}

/// The identifier of a setting in a game definition, for example `max_players`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SettingId(String);

impl SettingId {
    /// The identifier as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SettingId {
    type Error = String;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        let is_permitted =
            |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
        if !id.is_empty() && id.bytes().all(is_permitted) {
            Ok(Self(id))
        } else {
            Err(format!(
                "`{id}` is not a permitted name of a setting. Use `a` to `z`, `0` to `9`, and `_`"
            ))
        }
    }
}

impl From<SettingId> for String {
    fn from(id: SettingId) -> Self {
        id.0
    }
}

impl fmt::Display for SettingId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The value of a setting of a game. The game definition tells which values are permitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Value", into = "Value")]
pub enum SettingValue {
    /// A number.
    Number(u32),
    /// A text, or the name of a choice.
    Text(String),
}

impl TryFrom<Value> for SettingValue {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        match value {
            Value::Integer(number) => u32::try_from(number)
                .map(Self::Number)
                .map_err(|_| format!("{number} is out of range")),
            Value::String(text) => Ok(Self::Text(text)),
            _ => Err("use a number, or a text in quotation marks".to_owned()),
        }
    }
}

impl From<SettingValue> for Value {
    fn from(value: SettingValue) -> Self {
        match value {
            SettingValue::Number(number) => number.into(),
            SettingValue::Text(text) => text.into(),
        }
    }
}

/// The memory for a game in MiB.
///
/// For a Java game, it is the maximum of the Java heap. [`StartPlan::memory_limit`](crate::game::StartPlan::memory_limit)
/// is the limit of the isolation, and it is higher.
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

    /// Adds memory. The result is not more than the largest permitted value.
    pub(crate) fn plus(self, mib: u32) -> Self {
        Self(self.0.saturating_add(mib).min(Self::MAX))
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
    port: Option<PlayerPort>,
    settings: BTreeMap<SettingId, SettingValue>,
}

impl Default for PartialServer {
    fn default() -> Self {
        Self {
            game: None,
            access: Access::ThisComputer,
            memory_mib: MemoryMib::DEFAULT,
            port: None,
            settings: BTreeMap::new(),
        }
    }
}

/// A value that is incorrect together with the other values.
#[derive(Debug)]
pub(crate) struct Problem {
    pub(crate) key: Vec<String>,
    pub(crate) message: String,
}

/// Makes the final configuration, or lists the incorrect and missing values.
pub(crate) fn complete(
    partial: PartialConfig,
    games: &[GameDefinition],
) -> Result<Config, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut servers = BTreeMap::new();
    for (name, server) in partial.servers {
        match server.complete(games) {
            Ok(server) => {
                servers.insert(name, server);
            }
            Err(found) => problems.extend(found.into_iter().map(|problem| {
                let table = ["servers".to_owned(), name.as_str().to_owned()];
                let key = table.into_iter().chain(problem.key).collect();
                Problem { key, ..problem }
            })),
        }
    }
    if problems.is_empty() {
        Ok(Config {
            daemon: partial.daemon,
            network: partial.network,
            updates: partial.updates,
            addons: partial.addons,
            servers,
        })
    } else {
        Err(problems)
    }
}

impl PartialServer {
    /// Adds the defaults of the game. The keys of the problems are relative to the table of the server.
    fn complete(self, games: &[GameDefinition]) -> Result<Server, Vec<Problem>> {
        let game_problem = |message| {
            let key = vec!["game".to_owned()];
            Err(vec![Problem { key, message }])
        };
        let Some(id) = self.game else {
            return game_problem("this value is necessary, but no file sets it".to_owned());
        };
        let Some(game) = games.iter().find(|game| game.id == id) else {
            let known: Vec<_> = games
                .iter()
                .map(|game| format!("`{}`", game.id.as_str()))
                .collect();
            return game_problem(format!(
                "the software does not know the game `{}`. Use one of these: {}",
                id.as_str(),
                known.join(", ")
            ));
        };
        let settings = game.complete_settings(self.settings).map_err(|problems| {
            let problems = problems.into_iter().map(|(id, message)| Problem {
                key: vec!["settings".to_owned(), id.into()],
                message,
            });
            problems.collect::<Vec<_>>()
        })?;
        Ok(Server {
            game: id,
            access: self.access,
            memory_mib: self.memory_mib,
            port: self.port.unwrap_or(game.player_port().default),
            settings,
        })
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
    fn a_port_for_players_needs_no_administrator() {
        assert_eq!(PlayerPort::try_from(1024).unwrap().get(), 1024);
        for port in [0, 80, 1023] {
            assert!(PlayerPort::try_from(port).is_err(), "{port}");
        }
        let last = PlayerPort::try_from(u16::MAX).unwrap();
        assert_eq!(last.first_free(&[last].into()), None);
    }

    #[test]
    fn a_setting_is_a_number_or_a_text() {
        for (value, expected) in [
            (Value::from(8), SettingValue::Number(8)),
            (Value::from("easy"), SettingValue::Text("easy".to_owned())),
        ] {
            assert_eq!(SettingValue::try_from(value.clone()).unwrap(), expected);
            assert_eq!(Value::from(expected), value);
        }
        for value in [
            Value::from(-1),
            Value::from(4_294_967_296_i64),
            Value::from(true),
            Value::from(1.5),
            Value::from(vec!["a"]),
        ] {
            assert!(SettingValue::try_from(value.clone()).is_err(), "{value}");
        }
        for id in ["", "a-b", "A", "a b", "a.b", "../a"] {
            assert!(SettingId::try_from(id.to_owned()).is_err(), "{id}");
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
