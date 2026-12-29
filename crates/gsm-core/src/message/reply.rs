use std::{collections::BTreeMap, fmt::Write as _};

use serde::{Deserialize, Serialize};
use toml::Value;

use crate::{
    addon::{AccessMethod, Comparison},
    config::{Access, GameId, PlayerPort, ServerName},
    dependency::{Dependency, InstallationMethod},
    game::{AccessControl, Agreement, GameDefinition, Port, Setting, Version},
    server::Status,
    text::{LogLine, Secret},
};

/// The maximum number of lines in [`Reply::Log`]. The longest lines then fit into one message.
pub const MAX_LOG_LINES: usize = 200;

/// One message from the daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum DaemonMessage {
    /// The answer to a request.
    Reply {
        /// The number of the request.
        id: u32,
        /// The answer.
        reply: Reply,
    },
    /// The daemon refused a request, or the request failed.
    Refusal {
        /// The number of the request.
        id: u32,
        /// The cause, and what the user can do.
        message: String,
    },
    /// Something changed.
    Event(Event),
}

/// The answer to a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Reply {
    /// The daemon accepted the command. An [`Event`] shows the result of longer work.
    Accepted,
    /// The data of the daemon.
    Daemon {
        /// The version of the software.
        version: String,
    },
    /// The games that the software supports on this computer.
    Games(Vec<GameSummary>),
    /// The versions of a game. The newest version is the first.
    Versions(Vec<VersionSummary>),
    /// The game servers.
    Servers {
        /// The servers of the last correct configuration.
        servers: Vec<ServerSummary>,
        /// The errors of the present configuration. No server can start until the user corrects them.
        problem: Option<String>,
    },
    /// The newest lines of a log, with a maximum of [`MAX_LOG_LINES`]. The newest line is the last.
    Log(Vec<LogLine>),
    /// The password that the players need.
    Password(#[serde(serialize_with = "Secret::serialize_exposed")] Secret),
    /// The backups of a server. The newest backup is the first.
    Backups(Vec<BackupSummary>),
    /// All settings.
    Config(Vec<ConfigEntry>),
    /// The access methods of the selected add-ons.
    AddOns {
        /// The methods that the user can start. The list is empty in "Server Manager only" mode.
        methods: Vec<AccessMethod>,
        /// The methods that are in use.
        active: Vec<ActiveAddOn>,
    },
    /// The comparison of a game with the access methods of the selected add-ons.
    Comparisons(Vec<Comparison>),
    /// The steps for each player.
    PlayerSteps(PlayerSteps),
    /// The installation methods on this computer.
    InstallationMethods {
        /// The methods that the user can select.
        methods: Vec<InstallationMethod>,
        /// The causes why other methods are not available at this time.
        problems: Vec<String>,
    },
    /// The status of the software updates.
    Update(UpdateStatus),
}

/// A change that the daemon sends to all clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Event {
    /// A server is new, or its data changed.
    ServerChanged(ServerSummary),
    /// A server does not exist now.
    ServerRemoved {
        /// The name of the server.
        server: ServerName,
    },
    /// The work for a server failed. The state of the server does not show this problem.
    ServerProblem {
        /// The server.
        server: ServerName,
        /// The cause, and what the user can do.
        message: String,
    },
    /// The user must know this about a server, but it is not a problem.
    ServerNotice {
        /// The server.
        server: ServerName,
        /// The text for the user.
        message: String,
    },
    /// The progress of an installation or an update of a server.
    Progress {
        /// The server.
        server: ServerName,
        /// The number of bytes that are complete.
        done: u64,
        /// The full number of bytes, if the daemon knows it.
        total: Option<u64>,
    },
    /// A new line in the log of a server.
    LogLine {
        /// The server.
        server: ServerName,
        /// The line.
        line: LogLine,
    },
    /// The state of an access method changed.
    AddOnChanged(ActiveAddOn),
    /// The installation of a dependency ended.
    InstallationEnded {
        /// The dependency.
        dependency: Dependency,
        /// The cause of a failure. `None` after a correct installation.
        problem: Option<String>,
    },
    /// The status of the software updates changed.
    UpdateChanged(UpdateStatus),
}

/// The data of a game that a client needs to make a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameSummary {
    /// The identifier for the configuration.
    pub id: GameId,
    /// The name that the user sees.
    pub name: String,
    /// The method that keeps strangers out of the server. Some versions can have a weaker one.
    pub access: AccessControl,
    /// The agreement that the user must accept.
    pub agreement: Option<Agreement>,
    /// The ports for the players.
    pub ports: Vec<Port>,
    /// The settings that the user can change.
    pub settings: Vec<Setting>,
}

impl From<&GameDefinition> for GameSummary {
    fn from(game: &GameDefinition) -> Self {
        Self {
            id: game.id.clone(),
            name: game.name.clone(),
            access: game.access,
            agreement: game.agreement.clone(),
            ports: game.ports.clone(),
            settings: game.settings.clone(),
        }
    }
}

/// One version of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionSummary {
    /// The version.
    pub version: Version,
    /// The method that keeps strangers out of a server with this version.
    pub access_control: AccessControl,
}

/// One backup of the worlds of a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupSummary {
    /// The number of the backup. It is also the time of the backup, in milliseconds after 1970.
    pub backup: u64,
    /// The version of the server when the software made the backup.
    pub version: Version,
    /// The size of the backup file.
    pub bytes: u64,
    /// The backup file for the user.
    pub path: String,
}

/// The data of one game server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerSummary {
    /// The name of the server.
    pub server: ServerName,
    /// The game.
    pub game: GameId,
    /// The state.
    pub status: Status,
    /// The version of the installed server files.
    pub version: Option<Version>,
    /// The method that keeps strangers out of the installed version.
    pub access_control: Option<AccessControl>,
    /// The computers that can connect directly.
    pub access: Access,
    /// The port for the players.
    pub port: PlayerPort,
    /// The agreement that the user must accept before the installation. `None` if nothing is missing.
    pub missing_agreement: Option<Agreement>,
    /// The program of a different vendor that the user must install before the start. `None` if nothing is missing.
    pub missing_dependency: Option<Dependency>,
}

/// One value of the final configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigEntry {
    /// The full name of the value.
    pub key: String,
    /// The value.
    pub value: Value,
    /// The word `default`, or the file and the line that contain the value.
    pub source: String,
}

impl ConfigEntry {
    /// Writes settings in the TOML format.
    ///
    /// With `sources`, a comment after each value shows its source.
    #[must_use]
    pub fn to_toml(entries: &[Self], sources: bool) -> String {
        let mut tables: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for entry in entries {
            let (table, name) = entry.key.rsplit_once('.').unwrap_or(("", &entry.key));
            let mut line = format!("{name} = {}", entry.value);
            if sources {
                // A write to a `String` cannot fail.
                let _ = write!(line, "  # {}", entry.source);
            }
            tables.entry(table).or_default().push(line);
        }
        let tables = tables.into_iter();
        let tables = tables.map(|(table, lines)| format!("[{table}]\n{}\n", lines.join("\n")));
        tables.collect::<Vec<_>>().join("\n")
    }
}

impl From<&crate::config::Entry> for ConfigEntry {
    fn from(entry: &crate::config::Entry) -> Self {
        Self {
            key: entry.key.to_string(),
            value: entry.value.clone(),
            source: entry.source.to_string(),
        }
    }
}

/// An access method that is in use for a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveAddOn {
    /// The server.
    pub server: ServerName,
    /// The access method.
    pub method: AccessMethod,
    /// The state of the method.
    pub state: AddOnState,
}

/// The state of an access method for one server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum AddOnState {
    /// The connection is not available at this time.
    Starting,
    /// The players can connect.
    Operating {
        /// The address for the players.
        address: String,
    },
    /// The method stopped because the user or the server stopped it.
    Stopped,
    /// The method stopped because of a problem.
    Failed {
        /// The cause, and what the user can do.
        message: String,
    },
}

/// The steps that each player must do to connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerSteps {
    /// The address for the players.
    pub address: String,
    /// The steps in their order. They do not contain the password.
    pub steps: Vec<String>,
}

/// The status of the software updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateStatus {
    /// The version of the installed software.
    pub installed: String,
    /// The result of the last check.
    pub state: UpdateState,
}

/// The result of the last check for an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum UpdateState {
    /// The software made no check at this time.
    NotChecked,
    /// There is no newer version.
    UpToDate,
    /// There is a newer version.
    Available {
        /// The new version.
        version: String,
    },
    /// The new version is on the computer, and its signature is correct.
    Prepared {
        /// The new version.
        version: String,
    },
    /// The software could not confirm or get an update.
    Failed {
        /// The cause, and what the user can do.
        message: String,
    },
}
