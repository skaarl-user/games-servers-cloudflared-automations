use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use serde::{Deserialize, Deserializer, Serialize};

use super::{Placeholder, RelativePath, Setting, Template, Version, properties::PropertyName};
use crate::{
    addon::Protocol,
    config::{GameId, PlayerPort},
    text::ConsoleLine,
};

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
    /// The method that keeps strangers out of the server. [`GameDefinition::access_of`] also uses the version rules.
    pub access: AccessControl,
    /// The outgoing connections that the isolation permits.
    pub outgoing: Outgoing,
    /// The agreement that the user must accept first.
    pub agreement: Option<Agreement>,
    /// The ports for the players.
    pub ports: Vec<Port>,
    /// The settings that the user can change, in the order for the user.
    pub settings: Vec<Setting>,
    /// The files that the software writes before each start.
    pub files: BTreeMap<RelativePath, ServerFile>,
    /// The differences of some versions. If two rules have the same value, the last one wins.
    pub versions: Vec<VersionRule>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ready {
    /// The server is ready when it listens on this port. The players connect to the same port.
    pub port: Port,
    /// The time limit. After this time, the start is a failure.
    pub timeout: Duration,
}

/// The same condition with the name of the port in the definition.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReady {
    port: String,
    #[serde(rename = "timeout_seconds", deserialize_with = "seconds")]
    timeout: Duration,
}

/// The method that keeps strangers out of a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessControl {
    /// The server accepts only the players in its list.
    Allowlist,
    /// The server accepts only the names in its list, but it cannot examine the accounts of the players.
    ///
    /// A person who knows a name can use it. The software must warn the user before the installation.
    UncheckedAllowlist,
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
    pub default: PlayerPort,
}

/// The differences of some versions of a game, for example the correction of a security defect.
///
/// The user cannot turn off a version rule.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionRule {
    /// The first version.
    pub from: Version,
    /// The last version.
    pub to: Version,
    /// The method that keeps strangers out, if these versions have a weaker one.
    pub access: Option<AccessControl>,
    /// The outgoing connections, if they are different.
    pub outgoing: Option<Outgoing>,
    /// More arguments. They are before the arguments of the start.
    #[serde(default)]
    pub args: Vec<Template>,
    /// More files, or different values for the files of the definition.
    #[serde(default)]
    pub files: BTreeMap<RelativePath, ServerFile>,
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
    /// A text that is the same for each server.
    Text {
        /// The full contents. The software does not replace placeholders in it.
        text: String,
    },
}

impl ServerFile {
    fn templates(&self) -> impl Iterator<Item = &Template> {
        match self {
            Self::Properties { values } => Some(values.values()),
            Self::Text { .. } => None,
        }
        .into_iter()
        .flatten()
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
    ready: RawReady,
    backup: Vec<RelativePath>,
    access: AccessControl,
    #[serde(default)]
    outgoing: Outgoing,
    agreement: Option<Agreement>,
    ports: Vec<Port>,
    #[serde(default)]
    settings: Vec<Setting>,
    #[serde(default)]
    files: BTreeMap<RelativePath, ServerFile>,
    #[serde(default)]
    versions: Vec<VersionRule>,
}

impl TryFrom<RawDefinition> for GameDefinition {
    type Error = String;

    fn try_from(raw: RawDefinition) -> Result<Self, Self::Error> {
        raw.check()?;
        let ready = Ready {
            port: raw.port(&raw.ready.port)?.clone(),
            timeout: raw.ready.timeout,
        };
        Ok(Self {
            id: raw.id,
            name: raw.name,
            source: raw.source,
            start: raw.start,
            stop: raw.stop,
            ready,
            backup: raw.backup,
            access: raw.access,
            outgoing: raw.outgoing,
            agreement: raw.agreement,
            ports: raw.ports,
            settings: raw.settings,
            files: raw.files,
            versions: raw.versions,
        })
    }
}

impl GameDefinition {
    /// The port to which the players connect.
    #[must_use]
    pub fn player_port(&self) -> &Port {
        &self.ready.port
    }

    /// The method that keeps strangers out of a server with this version.
    #[must_use]
    pub fn access_of(&self, version: &Version) -> AccessControl {
        let rules = self.rules(version);
        rules
            .filter_map(|rule| rule.access)
            .last()
            .unwrap_or(self.access)
    }

    /// The rules for this version.
    pub(super) fn rules(&self, version: &Version) -> impl Iterator<Item = &VersionRule> {
        let is_in = move |rule: &&VersionRule| (&rule.from..=&rule.to).contains(&version);
        self.versions.iter().filter(is_in)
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
        self.check_versions()?;
        self.check_ports()?;
        self.check_settings()?;
        self.check_password()
    }

    fn check_versions(&self) -> Result<(), String> {
        if self.access == AccessControl::UncheckedAllowlist {
            return Err("`access` can be `unchecked-allowlist` only for some versions".to_owned());
        }
        for rule in &self.versions {
            let VersionRule { from, to, .. } = rule;
            if from > to {
                return Err(format!("the rule from {from} to {to} has no version"));
            }
            let weaker = (AccessControl::Allowlist, AccessControl::UncheckedAllowlist);
            if rule
                .access
                .is_some_and(|access| (self.access, access) != weaker)
            {
                return Err(format!(
                    "the rule from {from} to {to} has an `access` that is not correct"
                ));
            }
            for (path, file) in &rule.files {
                let is_safe = match (self.files.get(path), file) {
                    (None, _) => true,
                    // The port, the password, and the settings must stay.
                    (
                        Some(ServerFile::Properties { values: old }),
                        ServerFile::Properties { values: new },
                    ) => new
                        .keys()
                        .filter_map(|name| old.get(name))
                        .all(|value| value.placeholders().next().is_none()),
                    (Some(_), _) => false,
                };
                if !is_safe {
                    return Err(format!(
                        "the rule from {from} to {to} removes a value of the file `{path}`"
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_ports(&self) -> Result<(), String> {
        let ids: BTreeSet<&str> = self.ports.iter().map(|port| port.id.as_str()).collect();
        if ids.len() != self.ports.len() {
            return Err("two ports have the same `id`".to_owned());
        }
        for placeholder in self.placeholders() {
            if let Placeholder::Port(id) = placeholder {
                self.port(id)?;
            }
        }
        Ok(())
    }

    fn port(&self, id: &str) -> Result<&Port, String> {
        let mut ports = self.ports.iter();
        ports
            .find(|port| port.id == id)
            .ok_or_else(|| format!("there is no port with the `id` `{id}`"))
    }

    fn check_settings(&self) -> Result<(), String> {
        let is_setting = |placeholder: &Placeholder| matches!(placeholder, Placeholder::Setting(_));
        if self.args().flat_map(Template::placeholders).any(is_setting) {
            return Err(
                "`args` contains a setting. The program could read the value as an option"
                    .to_owned(),
            );
        }
        let ids: BTreeSet<_> = self.settings.iter().map(|setting| &setting.id).collect();
        if ids.len() != self.settings.len() {
            return Err("two settings have the same `id`".to_owned());
        }
        let used: BTreeSet<_> = self
            .placeholders()
            .filter_map(|placeholder| match placeholder {
                Placeholder::Setting(id) => Some(id),
                _ => None,
            })
            .collect();
        if let Some(id) = used.difference(&ids).next() {
            return Err(format!("there is no setting with the `id` `{id}`"));
        }
        if let Some(id) = ids.difference(&used).next() {
            return Err(format!("no file contains the setting `{id}`"));
        }
        self.settings.iter().try_for_each(Setting::check)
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
            .file_templates()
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

    fn placeholders(&self) -> impl Iterator<Item = &Placeholder> {
        let templates = self.args().chain(self.file_templates());
        templates.flat_map(Template::placeholders)
    }

    fn args(&self) -> impl Iterator<Item = &Template> {
        let start = self.start.values().flat_map(|start| &start.args);
        start.chain(self.versions.iter().flat_map(|rule| &rule.args))
    }

    fn file_templates(&self) -> impl Iterator<Item = &Template> {
        let rules = self.versions.iter().map(|rule| &rule.files);
        [&self.files]
            .into_iter()
            .chain(rules)
            .flat_map(BTreeMap::values)
            .flat_map(ServerFile::templates)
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
