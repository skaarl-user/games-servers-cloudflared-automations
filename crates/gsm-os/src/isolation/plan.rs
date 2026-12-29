//! The messages between the daemon and the launcher.

use std::path::PathBuf;

use gsm_core::game::{ConsoleEncoding, Outgoing};
use serde::{Deserialize, Serialize};

use super::Stop;

/// The task of the launcher. It is the first line of its input, so other programs cannot read it.
///
/// All paths are the paths that the launcher sees in the isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    /// What the launcher must not be able to reach.
    pub(crate) check: Targets,
    /// The address of the relay.
    pub(crate) relay: PathBuf,
    /// The directory of the game server.
    pub(crate) directory: PathBuf,
    /// The program of the game server.
    pub(crate) program: PathBuf,
    /// The arguments of this program.
    pub(crate) arguments: Vec<String>,
    /// More directories that the game server can read.
    pub(crate) readable: Vec<PathBuf>,
    /// The port where the game server listens.
    pub(crate) port: u16,
    /// The outgoing connections.
    pub(crate) outgoing: Outgoing,
    /// The encoding of the console commands.
    pub(crate) console_encoding: ConsoleEncoding,
    /// How to stop the game server.
    pub(crate) stop: Stop,
}

/// The objects outside the isolation that the launcher tries to reach before each start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Targets {
    /// A private file of the user.
    pub(crate) file: PathBuf,
    /// The address of the daemon.
    pub(crate) local_protocol: PathBuf,
    /// A port of the daemon on `127.0.0.1`.
    pub(crate) port: u16,
}

/// The first line of the output of the launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "isolation", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Report {
    /// All checks passed. The game server starts now.
    Confirmed,
    /// The operating system does not supply a layer of the isolation.
    NotAvailable {
        /// The cause for the user.
        cause: String,
    },
    /// A different launcher uses the server directory.
    InUse,
    /// The launcher reached an object outside the isolation.
    NotSafe {
        /// The cause for the user.
        cause: String,
    },
}
