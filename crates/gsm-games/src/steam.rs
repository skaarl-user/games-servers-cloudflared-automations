//! The games in the Steam library of the user.
//!
//! Steam downloads, verifies, and updates these files. The software only copies them.
//! The files belong to the user, so this module can follow links.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use gsm_core::game::RelativePath;

use crate::{Error, SteamError, error::file, key_values::Group};

/// The files with the data of Steam are small.
const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
/// On 2026-12-29, the Terraria server for Linux had 36 files.
const MAX_FILES: usize = 10_000;
const MAX_DEPTH: usize = 16;

/// All files of the game are complete.
const FULLY_INSTALLED: u32 = 1 << 2;
/// The user plays the game at this time.
const APP_RUNNING: u32 = 1 << 6;

/// The directory of an installed game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installation {
    pub(crate) directory: PathBuf,
    manifest: PathBuf,
    /// The number of the build. It changes with each update.
    build: String,
}

/// Finds the directories in which Steam can be.
#[cfg(windows)]
pub(crate) fn roots() -> Result<Vec<PathBuf>, Error> {
    const KEY: &str = r"Software\Valve\Steam";
    let path = gsm_os::registry_text_of_user(KEY, "SteamPath").map_err(file(KEY.as_ref()))?;
    Ok(path.map(PathBuf::from).into_iter().collect())
}

/// Finds the directories in which Steam can be.
///
/// Steam makes the link `~/.steam/steam`. The second directory is the default of Steam.
#[cfg(not(windows))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the function for Windows can give an error"
)]
pub(crate) fn roots() -> Result<Vec<PathBuf>, Error> {
    let variable = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let home = variable("HOME");
    let data = variable("XDG_DATA_HOME").or_else(|| Some(home.as_ref()?.join(".local/share")));
    let link = home.map(|home| home.join(".steam/steam"));
    Ok(link
        .into_iter()
        .chain(data.map(|data| data.join("Steam")))
        .collect())
}

/// Finds a game in all libraries of the Steam installations.
pub(crate) fn find(roots: &[PathBuf], app: u32) -> Result<Installation, Error> {
    let mut libraries = Vec::new();
    for root in roots {
        let list = root.join("steamapps").join("libraryfolders.vdf");
        if let Some(list) = group(&list)? {
            libraries.push(root.clone());
            libraries.extend(
                list.groups()
                    .filter_map(|group| group.text("path"))
                    .map(PathBuf::from),
            );
        }
    }
    if libraries.is_empty() {
        return Err(SteamError::NotFound.into());
    }
    for library in libraries {
        let steamapps = library.join("steamapps");
        let manifest = steamapps.join(format!("appmanifest_{app}.acf"));
        if let Some((name, build)) = installed(&manifest)? {
            return Ok(Installation {
                directory: steamapps.join("common").join(name),
                manifest,
                build,
            });
        }
    }
    Err(SteamError::GameNotInstalled.into())
}

impl Installation {
    /// All files of the game, as paths in its directory.
    pub(crate) fn files(&self, exclude: &[RelativePath]) -> Result<Vec<PathBuf>, Error> {
        let mut files = Vec::new();
        self.collect(Path::new(""), exclude, MAX_DEPTH, &mut files)?;
        Ok(files)
    }

    fn collect(
        &self,
        path: &Path,
        exclude: &[RelativePath],
        depth: usize,
        files: &mut Vec<PathBuf>,
    ) -> Result<(), Error> {
        let directory = self.directory.join(path);
        let depth = depth.checked_sub(1).ok_or(SteamError::TooManyFiles)?;
        for entry in fs::read_dir(&directory).map_err(file(&directory))? {
            let path = path.join(entry.map_err(file(&directory))?.file_name());
            if exclude
                .iter()
                .any(|other| path == Path::new(other.as_str()))
            {
                continue;
            }
            let full = self.directory.join(&path);
            if fs::metadata(&full).map_err(file(&full))?.is_dir() {
                self.collect(&path, exclude, depth, files)?;
            } else if files.len() == MAX_FILES {
                return Err(SteamError::TooManyFiles.into());
            } else {
                files.push(path);
            }
        }
        Ok(())
    }

    /// Makes sure that Steam did not start or complete an update after [`find`].
    pub(crate) fn confirm(&self) -> Result<(), Error> {
        match installed(&self.manifest)? {
            Some((_, build)) if build == self.build => Ok(()),
            _ => Err(SteamError::NotReady.into()),
        }
    }
}

/// Reads the directory name and the build of a game. `None` if the library does not contain the game.
fn installed(manifest: &Path) -> Result<Option<(String, String)>, Error> {
    let Some(game) = group(manifest)? else {
        return Ok(None);
    };
    let text = |name| {
        game.text(name)
            .ok_or_else(|| SteamError::UnknownFormat(manifest.to_owned()))
    };
    let state: u32 = text("StateFlags")?
        .parse()
        .map_err(|_| SteamError::UnknownFormat(manifest.to_owned()))?;
    if state & !APP_RUNNING != FULLY_INSTALLED {
        return Err(SteamError::NotReady.into());
    }
    let name = text("installdir")?;
    let mut parts = Path::new(name).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) {
        return Err(SteamError::UnknownFormat(manifest.to_owned()).into());
    }
    Ok(Some((name.to_owned(), text("buildid")?.to_owned())))
}

/// Reads a file of Steam. `None` if it does not exist.
fn group(path: &Path) -> Result<Option<Group>, Error> {
    let text = match read(path, MAX_TEXT_BYTES) {
        Err(error) if is_absent(&error) => return Ok(None),
        result => result.map_err(file(path))?,
    };
    str::from_utf8(&text)
        .ok()
        .and_then(Group::parse)
        .map(Some)
        .ok_or_else(|| SteamError::UnknownFormat(path.to_owned()).into())
}

/// A library can be on a drive that is not connected.
fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Reads a file with a maximum size.
pub(crate) fn read(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    use io::Read;

    let mut data = Vec::new();
    let file = fs::File::open(path)?;
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut data)?;
    if data.len() as u64 > max_bytes {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(data)
}

#[cfg(test)]
pub(crate) mod tests {
    use tempfile::TempDir;

    use super::*;

    const APP: u32 = 105_600;

    /// A Steam installation with Terraria in a second library.
    pub(crate) struct Steam(TempDir);

    impl Steam {
        pub(crate) fn new() -> Self {
            let steam = Self(tempfile::tempdir().unwrap());
            fs::create_dir_all(steam.game()).unwrap();
            fs::create_dir_all(steam.root().join("steamapps")).unwrap();
            let library = steam.library().display().to_string().replace('\\', r"\\");
            steam.set_libraries(&format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"/absent\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{library}\"\n\t}}\n}}\n"
            ));
            steam.set_state(4, "1");
            steam
        }

        fn root(&self) -> PathBuf {
            self.0.path().join("Steam")
        }

        fn library(&self) -> PathBuf {
            self.0.path().join("library")
        }

        pub(crate) fn roots(&self) -> Vec<PathBuf> {
            vec![self.0.path().join("absent"), self.root()]
        }

        /// The directory of the game.
        pub(crate) fn game(&self) -> PathBuf {
            self.library().join("steamapps/common/Terraria")
        }

        fn set_libraries(&self, text: &str) {
            fs::write(self.root().join("steamapps/libraryfolders.vdf"), text).unwrap();
        }

        fn set_manifest(&self, text: &str) {
            let path = format!("steamapps/appmanifest_{APP}.acf");
            fs::write(self.library().join(path), text).unwrap();
        }

        pub(crate) fn set_state(&self, state: u32, build: &str) {
            self.set_manifest(&manifest(&state.to_string(), "Terraria", build));
        }

        fn find(&self) -> Result<Installation, SteamError> {
            steam_error(find(&self.roots(), APP))
        }
    }

    fn manifest(state: &str, directory: &str, build: &str) -> String {
        format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{APP}\"\n\t\"StateFlags\"\t\t\"{state}\"\n\t\"installdir\"\t\t\"{directory}\"\n\t\"buildid\"\t\t\"{build}\"\n}}\n"
        )
    }

    fn steam_error<T>(result: Result<T, Error>) -> Result<T, SteamError> {
        result.map_err(|error| match error {
            Error::Steam(error) => error,
            error => panic!("{error}"),
        })
    }

    #[test]
    fn finds_the_game_in_a_second_library() {
        let steam = Steam::new();
        let installation = steam.find().unwrap();
        assert_eq!(installation.directory, steam.game());
        installation.confirm().unwrap();
        // The user can play while the software copies the server.
        steam.set_state(4 + 64, "1");
        assert_eq!(steam.find().unwrap(), installation);
        installation.confirm().unwrap();
        steam.set_state(4, "2");
        assert_eq!(
            steam_error(installation.confirm()),
            Err(SteamError::NotReady)
        );
    }

    #[test]
    fn tells_the_cause_if_the_game_is_not_usable() {
        let steam = Steam::new();
        for state in [0, 1, 2, 6, 1026, 1024 + 4] {
            steam.set_state(state, "1");
            assert_eq!(steam.find(), Err(SteamError::NotReady), "{state}");
        }
        let error = steam_error(find(&steam.roots(), 1)).unwrap_err();
        assert_eq!(error, SteamError::GameNotInstalled);
        let error = steam_error(find(&steam.roots()[..1], APP)).unwrap_err();
        assert_eq!(error, SteamError::NotFound);
        assert_eq!(steam_error(find(&[], APP)), Err(SteamError::NotFound));
    }

    #[test]
    fn an_unknown_format_is_an_error() {
        let steam = Steam::new();
        for text in [
            String::new(),
            "\"AppState\" { }".to_owned(),
            manifest("a", "Terraria", "1"),
            // The name must be one directory in the library.
            manifest("4", "", "1"),
            manifest("4", "..", "1"),
            manifest("4", "../Terraria", "1"),
            manifest("4", "/etc", "1"),
        ] {
            steam.set_manifest(&text);
            let error = steam.find().unwrap_err();
            assert!(matches!(error, SteamError::UnknownFormat(_)), "{text}");
        }
        steam.set_state(4, "1");
        steam.set_libraries("{");
        assert!(matches!(steam.find(), Err(SteamError::UnknownFormat(_))));
    }

    #[test]
    fn lists_the_files_without_the_excluded_directory() {
        let steam = Steam::new();
        for path in ["Content/a", "lib/Content", "lib/a/b", "server"] {
            let path = steam.game().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let installation = steam.find().unwrap();
        let mut files = installation
            .files(&["Content".to_owned().try_into().unwrap()])
            .unwrap();
        files.sort();
        assert_eq!(
            files,
            ["lib/Content", "lib/a/b", "server"].map(PathBuf::from)
        );

        fs::create_dir_all(steam.game().join("a/".repeat(MAX_DEPTH))).unwrap();
        let error = steam_error(installation.files(&[])).unwrap_err();
        assert_eq!(error, SteamError::TooManyFiles);
    }

    #[test]
    fn a_file_has_a_maximum_size() {
        let steam = Steam::new();
        let path = steam.game().join("a");
        fs::write(&path, "abc").unwrap();
        assert_eq!(read(&path, 3).unwrap(), b"abc");
        let error = read(&path, 2).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    }
}
