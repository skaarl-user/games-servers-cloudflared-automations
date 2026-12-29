use std::{
    io,
    path::{Path, PathBuf},
};

use gsm_core::game::Version;

/// The software cannot find, install, or verify the server files of a game.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A game definition in the program is not correct.
    #[error("the definition of a game is not correct: {0}")]
    Definition(String),
    /// The game has no server for this operating system.
    #[error("the software cannot install this game on this operating system")]
    PlatformNotSupported,
    /// A request or a download failed.
    #[error(transparent)]
    Network(#[from] gsm_net::Error),
    /// Mojang changed the format of its data, or the data is not complete.
    #[error("the software cannot use the data of Mojang: {0}")]
    MojangData(String),
    /// The source does not have this version, or the software does not permit it.
    #[error("the version {0} of this game is not available")]
    VersionNotAvailable(Version),
    /// The Steam installation of the game is not usable.
    #[error(transparent)]
    Steam(#[from] SteamError),
    /// The new version is older than the installed version.
    #[error(
        "the server has the version {installed}, and {selected} is older. An older server can damage the world, \
         so the software did not change the server files. Make a new server for the version {selected}"
    )]
    OlderVersion {
        /// The version of the installed server files.
        installed: Version,
        /// The version that the user or the source selected.
        selected: Version,
    },
    /// The server files would replace the world.
    #[error(
        "the new server files contain `{0}`, but this is the location of the world. The software did not change the server files"
    )]
    WorldInTheWay(String),
    /// A server file is not the file that the software installed.
    #[error(
        "the server file `{0}` changed after its installation, so the server cannot start. \
         Possibly a hacked game server changed it. Update the server to install its files again"
    )]
    FileChanged(String),
    /// The operating system refused an operation with a file.
    #[error("the software cannot use `{}`: {source}", path.display())]
    File {
        /// The file or the directory.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
}

/// Adds the path to an error of the operating system.
pub(crate) fn file(path: &Path) -> impl FnOnce(io::Error) -> Error {
    move |source| Error::File {
        path: path.to_owned(),
        source,
    }
}

/// The software cannot use the Steam installation of a game.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SteamError {
    /// Steam is not on this computer.
    #[error("the software did not find Steam. Install Steam and the game first")]
    NotFound,
    /// The game is not on this computer.
    #[error("the game is not installed in Steam. Install it in Steam first")]
    GameNotInstalled,
    /// Steam changes the files of the game, or it must update them.
    #[error(
        "Steam must complete the installation or the update of the game first. Open Steam, and then try again"
    )]
    NotReady,
    /// The game contains no server for this operating system.
    #[error(
        "the Steam installation of the game contains no `{0}`. \
         If you use Proton on Linux, turn it off in the properties of the game, and let Steam install the Linux version"
    )]
    NoServer(String),
    /// The program contains no version.
    #[error("the software cannot find the version of the game in `{0}`")]
    NoVersion(String),
    /// The software does not know the format of a file of Steam.
    #[error("the software cannot read the Steam file `{}`", .0.display())]
    UnknownFormat(PathBuf),
    /// The directory of the game contains too many files.
    #[error(
        "the directory of the game contains more files than the software permits. Remove the files that you added"
    )]
    TooManyFiles,
}
