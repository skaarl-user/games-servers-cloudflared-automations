//! The programs that a game server or an add-on needs, and their installation methods.
//!
//! The crate `gsm-deps` finds the methods that are available on the computer (ADR 0007).

use std::fmt;

use serde::{Deserialize, Serialize};

/// A program of a different vendor that a game server or an add-on needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Dependency {
    /// Java for a Minecraft server. One computer can need more than one version.
    Java {
        /// The major version, for example 25.
        version: u16,
    },
    /// The XNA Framework for the Terraria server on Windows.
    Xna,
    /// The program `cloudflared`.
    Cloudflared,
    /// Tailscale.
    Tailscale,
}

/// The name for the user, for example `Java 25`.
impl fmt::Display for Dependency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Java { version } => write!(formatter, "Java {version}"),
            Self::Xna => formatter.write_str("the XNA Framework"),
            Self::Cloudflared => formatter.write_str("cloudflared"),
            Self::Tailscale => formatter.write_str("Tailscale"),
        }
    }
}

/// One method to install a dependency on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallationMethod {
    /// The identifier in the command that starts the method, for example `winget`.
    pub id: String,
    /// The location of the installation files.
    pub source: String,
    /// The publisher of the dependency.
    pub publisher: String,
    /// The version that the method installs, if the source gives it.
    pub version: Option<String>,
    /// The operating system asks for administrator rights.
    pub needs_administrator: bool,
    /// The program or the person that updates the dependency later.
    pub updated_by: String,
    /// The software recommends this method. A maximum of one method has this value.
    pub recommended: bool,
    /// The person or the program that starts the installation.
    pub start: InstallationStart,
}

/// The person or the program that starts an installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum InstallationStart {
    /// The software starts the installation after the selection of the user.
    Software,
    /// The user must type this command. The software only shows it.
    User {
        /// The command, for example for `pacman`.
        command: String,
    },
}
