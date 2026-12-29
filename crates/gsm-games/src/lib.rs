//! The games of the game server manager (ADR 0006).
//!
//! - [`definitions`] gives the description of each game as data.
//! - [`Sources`] finds the server files of a game, verifies them, and puts them into the server directory.
//! - [`InstalledFiles`] remembers these files. The daemon examines them before each start.
//! - [`Backups`] copies the worlds of a server, and restores them.
//!
//! A hacked game server controls its directory. Thus, each access uses [`ServerDirectory`].
//! The game server must not operate during an installation, a backup, or a restoration.
#![forbid(unsafe_code)]

mod backup;
mod error;
mod installed;
mod key_values;
mod mojang;
mod program_version;
mod sources;
mod staging;
mod steam;

use gsm_core::game::GameDefinition;
#[cfg(doc)]
use gsm_os::server_directory::ServerDirectory;

pub use backup::{Backup, BackupError, Backups, MAX_BACKUPS};
pub use error::{Error, SteamError};
pub use installed::InstalledFiles;
pub use sources::{Progress, Release, Sources};

const DEFINITIONS: [&str; 2] = [
    include_str!("../games/minecraft-java.toml"),
    include_str!("../games/terraria.toml"),
];

/// Reads the definitions of all games. They are a part of the program.
///
/// # Errors
///
/// A definition is not correct. The tests of this crate make sure that this does not occur in a release.
pub fn definitions() -> Result<Vec<GameDefinition>, Error> {
    DEFINITIONS
        .iter()
        .map(|text| toml::from_str(text).map_err(|error| Error::Definition(error.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_definitions_are_correct() {
        let ids: Vec<_> = super::definitions()
            .unwrap()
            .into_iter()
            .map(|game| String::from(game.id))
            .collect();
        assert_eq!(ids, ["minecraft-java", "terraria"]);
    }
}
