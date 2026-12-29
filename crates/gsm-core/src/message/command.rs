use serde::{Deserialize, Serialize};
use toml::Value;

use crate::{
    addon::AccessMethod,
    config::{GameId, ServerName},
    dependency::Dependency,
    text::ConsoleLine,
};

/// One command from a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// A number that the client selects. The answer contains the same number.
    pub id: u32,
    /// The command.
    pub command: Command,
}

/// The commands of the clients.
///
/// The daemon examines each command again with its own state. A permitted message is not a permitted action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Command {
    /// List the games that the software supports. The answer is `Games`.
    ListGames,

    /// List the game servers. The answer is `Servers`.
    ListServers,
    /// Add a game server to the configuration.
    CreateServer {
        /// The name of the new server.
        server: ServerName,
        /// The game.
        game: GameId,
        /// The address of the agreement that the user accepted. The daemon compares it with the game.
        accepted_agreement: Option<String>,
    },
    /// Install the server files.
    InstallServer {
        /// The server.
        server: ServerName,
    },
    /// Start a server.
    StartServer {
        /// The server.
        server: ServerName,
    },
    /// Save the world and stop a server.
    StopServer {
        /// The server.
        server: ServerName,
    },
    /// Stop a server without a save. This is the answer to `Stopping { overdue: true }`.
    StopServerByForce {
        /// The server.
        server: ServerName,
    },
    /// Make a backup, and update the server files.
    UpdateServer {
        /// The server.
        server: ServerName,
    },
    /// Remove a server with its worlds.
    RemoveServer(Removal),
    /// Send a command to the console of a server.
    SendToConsole {
        /// The server.
        server: ServerName,
        /// The console command.
        line: ConsoleLine,
    },
    /// Read the newest lines of the log of a server. The answer is `Log`.
    ReadLog {
        /// The server.
        server: ServerName,
    },
    /// Show the password that the players need. The answer is `Password`.
    ShowPassword {
        /// The server.
        server: ServerName,
    },

    /// Show all settings with their sources. The answer is `Config`.
    ShowConfig,
    /// Set one value in the file of the GUI.
    SetConfigValue {
        /// The full name of the value, for example `daemon.log_level`.
        key: String,
        /// The new value. The daemon examines it with the rules of the configuration.
        value: Value,
    },

    /// List the access methods of the selected add-ons. The answer is `AddOns`.
    ListAddOns,
    /// Compare a game with the selected add-ons. The answer is `Comparisons`.
    CompareAddOns {
        /// The game.
        game: GameId,
    },
    /// Make a server available through an access method.
    StartAddOn {
        /// The server.
        server: ServerName,
        /// The access method.
        method: AccessMethod,
    },
    /// Stop an access method for a server.
    StopAddOn {
        /// The server.
        server: ServerName,
        /// The access method.
        method: AccessMethod,
    },
    /// Show the steps that each player must do. The answer is `PlayerSteps`.
    ShowPlayerSteps {
        /// The server.
        server: ServerName,
        /// The access method.
        method: AccessMethod,
    },

    /// List the installation methods on this computer. The answer is `InstallationMethods`.
    ListInstallationMethods {
        /// The program to install.
        dependency: Dependency,
    },
    /// Start an installation method.
    StartInstallation {
        /// The program to install.
        dependency: Dependency,
        /// The identifier of the method.
        method: String,
    },

    /// Show the status of the software updates. The answer is `Update`.
    ShowUpdateStatus,
    /// Search for a new version of the software now.
    CheckForUpdate,
    /// Download and verify the new version of the software.
    PrepareUpdate,
}

/// The confirmed removal of a server with its worlds.
///
/// This value exists only if the user typed the name of the server correctly.
/// This is also true for a message, because [`decode`](super::decode) uses the same check.
///
/// ```
/// use gsm_core::{config::ServerName, message::Removal};
///
/// let server = ServerName::try_from("survival".to_owned()).unwrap();
/// assert!(Removal::confirm(server.clone(), "creative").is_err());
/// assert!(Removal::confirm(server, "survival").is_ok());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "UnconfirmedRemoval", into = "UnconfirmedRemoval")]
pub struct Removal(ServerName);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnconfirmedRemoval {
    server: ServerName,
    confirmation: String,
}

impl Removal {
    /// Compares the text of the user with the name of the server.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the text is not the name.
    pub fn confirm(server: ServerName, confirmation: &str) -> Result<Self, String> {
        if confirmation == server.as_str() {
            Ok(Self(server))
        } else {
            Err(format!(
                "the confirmation is not correct. Type `{}` to remove this server and its worlds",
                server.as_str()
            ))
        }
    }

    /// The server to remove.
    #[must_use]
    pub fn server(&self) -> &ServerName {
        &self.0
    }
}

impl TryFrom<UnconfirmedRemoval> for Removal {
    type Error = String;

    fn try_from(removal: UnconfirmedRemoval) -> Result<Self, Self::Error> {
        Self::confirm(removal.server, &removal.confirmation)
    }
}

impl From<Removal> for UnconfirmedRemoval {
    fn from(Removal(server): Removal) -> Self {
        Self {
            confirmation: server.as_str().to_owned(),
            server,
        }
    }
}
