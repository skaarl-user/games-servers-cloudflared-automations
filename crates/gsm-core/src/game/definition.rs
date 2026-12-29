use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use serde::{Deserialize, Deserializer, Serialize};

use super::{Placeholder, RelativePath, Template, Version, properties::PropertyName};
use crate::{addon::Protocol, config::GameId, text::ConsoleLine};

/// The description of one game (ADR 0006).
///
/// The conversion from TOML examines the full definition. An unknown key is an error.
/// The format is in `docs/architecture/game-definitions.md`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawDefinition")]
#[non_exhaustive]
pub struct GameDefinition {
    /// The identifier that the configuration uses.
    pub id: GameId,
    /// The name that the user sees.
    pub name: String,
    /// The origin of the server files.
    pub source: Source,
    /// The start on each operating system. The software does not offer the game on other systems.
    pub start: BTreeMap<Platform, Start>,
    /// The correct method to stop the server.
    pub stop: Stop,
    /// The condition that shows that the server operates.
    pub ready: Ready,
    /// The files and directories of the world.
    pub backup: Vec<RelativePath>,
    /// The method that keeps strangers out of the server.
    pub access: AccessControl,
    /// The outgoing connections that the isolation permits.
    pub outgoing: Outgoing,
    /// The agreement that the user must accept first.
    pub agreement: Option<Agreement>,
    /// The ports for the players.
    pub ports: Vec<Port>,
    /// The files that the software writes before each start.
    pub files: BTreeMap<RelativePath, ServerFile>,
}

/// The origin of the server files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Source {
    /// The version list of Mojang. The server file gets the name `server.jar`.
    Mojang {
        /// The software does not offer an older version, for example because of a known defect.
        oldest_version: Version,
    },
    /// A game in the Steam library of the user. The software copies the files of the game into the server directory.
    SteamLibrary {
        /// The number of the game in Steam.
        app: u32,
        /// The files and directories of the game that the server does not need.
        exclude: Vec<RelativePath>,
        /// The Windows program that contains the version of the game. Steam does not supply this version.
        version_file: RelativePath,
    },
}

/// An operating system that the software supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    /// Windows 11.
    Windows,
    /// Linux.
    Linux,
}

/// The program of the server and its arguments. There is no shell.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// The software that the program needs.
    pub runtime: Runtime,
    /// The program.
    pub program: Program,
    /// The arguments. Other programs can see them, so they cannot contain a password.
    pub args: Vec<Template>,
    /// The encoding of the console commands.
    #[serde(default)]
    pub console_encoding: ConsoleEncoding,
}

/// The encoding in which a server program reads its console commands.
///
/// With an incorrect encoding, the server ignores all commands. It then does not save the world when it stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConsoleEncoding {
    /// UTF-8.
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    /// UTF-16, with the low byte first. Some programs for Windows use it, for example the Terraria server.
    #[serde(rename = "utf-16")]
    Utf16,
}

/// The software that a server program needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Runtime {
    /// Java. The source of the server files gives the version.
    Java,
    /// The XNA Framework of Microsoft.
    Xna,
    /// Nothing.
    None,
}

/// The program that the launcher starts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum Program {
    /// `{java}`: the Java program for this server.
    Java,
    /// A program in the directory of the server.
    File(RelativePath),
}

impl TryFrom<String> for Program {
    type Error = String;

    fn try_from(program: String) -> Result<Self, Self::Error> {
        if program == "{java}" {
            Ok(Self::Java)
        } else {
            RelativePath::try_from(program).map(Self::File)
        }
    }
}

/// The correct method to stop a server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// The console command that saves the world and stops the server.
    pub console: ConsoleLine,
    /// The time limit. After this time, the software asks the user.
    #[serde(rename = "timeout_seconds", deserialize_with = "seconds")]
    pub timeout: Duration,
}

/// The condition that shows that a server operates.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ready {
    /// The server is ready when it listens on this port.
    pub port: String,
    /// The time limit. After this time, the start is a failure.
    #[serde(rename = "timeout_seconds", deserialize_with = "seconds")]
    pub timeout: Duration,
}

/// The method that keeps strangers out of a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessControl {
    /// The server accepts only the players in its list.
    Allowlist,
    /// The server accepts only the players who know its password.
    Password,
}

/// The outgoing connections that the isolation permits to a server (ADR 0011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outgoing {
    /// No connections.
    #[default]
    None,
    /// Connections to the internet, for example to verify the accounts of the players.
    Https,
}

/// An agreement of the vendor. The software never accepts it without the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agreement {
    /// The name that the user sees.
    pub name: String,
    /// The address of the text.
    pub url: String,
}

/// One port of a server for the players.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    /// The name in the definition, for example `game`.
    pub id: String,
    /// The protocol of the traffic.
    pub protocol: Protocol,
    /// The port number that the players use normally.
    pub default: u16,
}

/// A file that the software writes before each start.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "format", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ServerFile {
    /// Lines with `name=value`.
    Properties {
        /// The values. The software replaces the full file, so the server uses its default for each other value.
        values: BTreeMap<PropertyName, Template>,
    },
}

impl ServerFile {
    fn templates(&self) -> impl Iterator<Item = &Template> {
        let Self::Properties { values } = self;
        values.values()
    }
}

/// A definition before the rules for the full definition.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDefinition {
    id: GameId,
    name: String,
    source: Source,
    start: BTreeMap<Platform, Start>,
    stop: Stop,
    ready: Ready,
    backup: Vec<RelativePath>,
    access: AccessControl,
    #[serde(default)]
    outgoing: Outgoing,
    agreement: Option<Agreement>,
    ports: Vec<Port>,
    #[serde(default)]
    files: BTreeMap<RelativePath, ServerFile>,
}

impl TryFrom<RawDefinition> for GameDefinition {
    type Error = String;

    fn try_from(raw: RawDefinition) -> Result<Self, Self::Error> {
        raw.check()?;
        Ok(Self {
            id: raw.id,
            name: raw.name,
            source: raw.source,
            start: raw.start,
            stop: raw.stop,
            ready: raw.ready,
            backup: raw.backup,
            access: raw.access,
            outgoing: raw.outgoing,
            agreement: raw.agreement,
            ports: raw.ports,
            files: raw.files,
        })
    }
}

impl RawDefinition {
    /// Examines the rules that apply to more than one key.
    fn check(&self) -> Result<(), String> {
        if self.start.is_empty() {
            return Err("`start` contains no operating system".to_owned());
        }
        if self.backup.is_empty() {
            return Err("`backup` is empty. An update could then destroy the world".to_owned());
        }
        if let Some(agreement) = &self.agreement
            && !agreement.url.starts_with("https://")
        {
            return Err("`agreement.url` does not start with `https://`".to_owned());
        }
        for start in self.start.values() {
            if (start.runtime == Runtime::Java) != (start.program == Program::Java) {
                return Err("use the runtime `java` and the program `{java}` together".to_owned());
            }
        }
        self.check_ports()?;
        self.check_password()
    }

    fn check_ports(&self) -> Result<(), String> {
        let ids: BTreeSet<&str> = self.ports.iter().map(|port| port.id.as_str()).collect();
        if ids.len() != self.ports.len() {
            return Err("two ports have the same `id`".to_owned());
        }
        if self.ports.iter().any(|port| port.default == 0) {
            return Err("0 is not a port number".to_owned());
        }
        let used = self
            .args()
            .chain(self.files.values().flat_map(ServerFile::templates))
            .flat_map(Template::placeholders)
            .filter_map(|placeholder| match placeholder {
                Placeholder::Port(id) => Some(id),
                Placeholder::MemoryMib | Placeholder::Password => None,
            });
        match used
            .chain([&self.ready.port])
            .find(|id| !ids.contains(id.as_str()))
        {
            Some(id) => Err(format!("there is no port with the `id` `{id}`")),
            None => Ok(()),
        }
    }

    fn check_password(&self) -> Result<(), String> {
        let is_password = |placeholder: &Placeholder| *placeholder == Placeholder::Password;
        if self
            .args()
            .flat_map(Template::placeholders)
            .any(is_password)
        {
            return Err(
                "`args` contains `{password}`, but other programs can see the arguments".to_owned(),
            );
        }
        let in_files = self
            .files
            .values()
            .flat_map(ServerFile::templates)
            .flat_map(Template::placeholders)
            .any(is_password);
        match (self.access, in_files) {
            (AccessControl::Password, false) => Err(
                "`access` is `password`, but no file contains `{password}`. \
                 The server would accept each player"
                    .to_owned(),
            ),
            (AccessControl::Allowlist, true) => {
                Err("a file contains `{password}`, but `access` is not `password`".to_owned())
            }
            _ => Ok(()),
        }
    }

    fn args(&self) -> impl Iterator<Item = &Template> {
        self.start.values().flat_map(|start| &start.args)
    }
}

fn seconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
    match u16::deserialize(deserializer)? {
        0 => Err(serde::de::Error::custom(
            "a time limit of 0 is not permitted",
        )),
        seconds => Ok(Duration::from_secs(seconds.into())),
    }
}
