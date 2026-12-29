use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use gsm_core::{
    dependency::Dependency,
    game::{GameDefinition, Platform, Program, RelativePath, Runtime, Source, Version},
};
use gsm_net::{Download, HttpClient};
use gsm_os::server_directory::ServerDirectory;

use crate::{
    Error, InstalledFiles, SteamError,
    error::file,
    installed::RecordingReader,
    mojang,
    program_version::program_version,
    staging::{self, Staging, remove_if_present},
    steam::{self, Installation},
};

/// The name of the Minecraft server in the server directory. The game definition contains the same name.
const MOJANG_SERVER: &str = "server.jar";
/// The program with the version is in the memory while the software reads it.
const MAX_PROGRAM_BYTES: u64 = 256 * 1024 * 1024;

/// Finds and installs the server files of the games.
#[derive(Debug, Clone)]
pub struct Sources {
    client: HttpClient,
    downloads: PathBuf,
}

/// The server files of one version, before the installation.
#[derive(Debug, Clone)]
pub struct Release {
    version: Version,
    dependency: Option<Dependency>,
    /// The file that the operating system must be able to start.
    program: Option<RelativePath>,
    /// The locations of the world. An installation never changes them.
    world: Vec<RelativePath>,
    origin: Origin,
}

#[derive(Debug, Clone)]
enum Origin {
    Mojang(Download),
    Steam {
        installation: Installation,
        exclude: Vec<RelativePath>,
    },
}

/// The progress of an installation or of a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The number of bytes that are complete.
    pub done: u64,
    /// The full number of bytes, if the software knows it.
    pub total: Option<u64>,
}

/// A file for the server directory.
struct NewFile {
    /// The path in the server directory.
    path: PathBuf,
    source: PathBuf,
}

impl Release {
    fn new(
        game: &GameDefinition,
        platform: Platform,
        version: Version,
        java: Option<u16>,
        origin: Origin,
    ) -> Result<Self, Error> {
        let start = game
            .start
            .get(&platform)
            .ok_or(Error::PlatformNotSupported)?;
        let dependency = match (start.runtime, java) {
            (Runtime::Java, Some(version)) => Some(Dependency::Java { version }),
            (Runtime::Java, None) => {
                let message = "the source does not give the version of Java";
                return Err(Error::Definition(message.to_owned()));
            }
            (Runtime::Xna, _) => Some(Dependency::Xna),
            (Runtime::None, _) => None,
        };
        let program = match &start.program {
            Program::Java => None,
            Program::File(path) => Some(path.clone()),
        };
        if let (Origin::Steam { installation, .. }, Some(program)) = (&origin, &program)
            && !installation.directory.join(program.as_str()).is_file()
        {
            return Err(SteamError::NoServer(program.to_string()).into());
        }
        Ok(Self {
            version,
            dependency,
            program,
            world: game.backup.clone(),
            origin,
        })
    }

    /// The version. The players need the same version of the game.
    #[must_use]
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The program of a different vendor that this version needs, for example Java 25.
    #[must_use]
    pub fn dependency(&self) -> Option<Dependency> {
        self.dependency
    }
}

impl Sources {
    /// Uses `downloads` for temporary files. [`gsm_os::private::create_directory`] made this directory.
    #[must_use]
    pub fn new(client: HttpClient, downloads: PathBuf) -> Self {
        Self { client, downloads }
    }

    /// Lists the versions that the user can install. The newest version is the first.
    ///
    /// For a game in Steam, the list contains only the version that the user installed there.
    ///
    /// # Errors
    ///
    /// The source is not available, or its data is not correct.
    pub async fn versions(&self, game: &GameDefinition) -> Result<Vec<Version>, Error> {
        match &game.source {
            Source::Mojang { oldest_version } => {
                let offers = mojang::offers(&self.client, oldest_version).await?;
                Ok(offers.into_iter().map(|offer| offer.version).collect())
            }
            Source::SteamLibrary {
                app, version_file, ..
            } => {
                let (_, version) = steam_game(*app, version_file.clone()).await?;
                Ok(vec![version])
            }
        }
    }

    /// Finds the server files of a version. Without a version, the result is the newest one.
    ///
    /// This function changes nothing. Compare the result with the installed version to find an update.
    ///
    /// # Errors
    ///
    /// The source is not available, or it does not have this version for this operating system.
    pub async fn find(
        &self,
        game: &GameDefinition,
        platform: Platform,
        version: Option<&Version>,
    ) -> Result<Release, Error> {
        match &game.source {
            Source::Mojang { oldest_version } => {
                let offers = mojang::offers(&self.client, oldest_version).await?;
                let offer = mojang::select(offers, version)?;
                let server = mojang::server(&self.client, &offer).await?;
                Release::new(
                    game,
                    platform,
                    offer.version,
                    Some(server.java),
                    Origin::Mojang(server.download),
                )
            }
            Source::SteamLibrary {
                app,
                exclude,
                version_file,
            } => {
                let (installation, found) = steam_game(*app, version_file.clone()).await?;
                if let Some(version) = version.filter(|version| **version != found) {
                    return Err(Error::VersionNotAvailable(version.clone()));
                }
                let origin = Origin::Steam {
                    installation,
                    exclude: exclude.clone(),
                };
                Release::new(game, platform, found, None, origin)
            }
        }
    }

    /// Puts the server files into the server directory. The same function does an update.
    ///
    /// - `directory` is the directory that [`gsm_os::isolation::create_server_directory`] made.
    /// - `installed` is the record of the present files, if the directory contains server files.
    /// - Save the result as the new record.
    ///
    /// The software first writes all new files, and then it replaces the old ones.
    /// If the computer stops during the replacement, [`InstalledFiles::verify`] refuses the files. A new update corrects this.
    ///
    /// # Errors
    ///
    /// The new files are not complete or not correct, or they are older than the installed files.
    pub async fn install(
        &self,
        release: &Release,
        directory: &Path,
        installed: Option<&InstalledFiles>,
        mut on_progress: impl FnMut(Progress) + Send + 'static,
    ) -> Result<InstalledFiles, Error> {
        if let Some(installed) = installed.filter(|old| old.version > release.version) {
            return Err(Error::OlderVersion {
                installed: installed.version.clone(),
                selected: release.version.clone(),
            });
        }
        // The operating system deletes this directory and its contents at the end of the function.
        let downloads = tempfile::Builder::new()
            .prefix("server-")
            .tempdir_in(&self.downloads)
            .map_err(file(&self.downloads))?;
        if let Origin::Mojang(download) = &release.origin {
            let path = downloads.path().join(MOJANG_SERVER);
            let progress = |progress: gsm_net::Progress| {
                on_progress(Progress {
                    done: progress.received,
                    total: progress.total,
                });
            };
            self.client.download(download, &path, progress).await?;
        }
        let (release, installed) = (release.clone(), installed.cloned());
        let directory = directory.to_owned();
        let work = move || {
            let files = release.origin.files(downloads.path())?;
            let directory = ServerDirectory::open(&directory).map_err(file(&directory))?;
            let on_progress: &mut dyn FnMut(Progress) = match release.origin {
                // The download was the slow part, and its progress is complete.
                Origin::Mojang(_) => &mut |_| (),
                Origin::Steam { .. } => &mut on_progress,
            };
            replace(
                &directory,
                &release,
                &files,
                installed.as_ref(),
                on_progress,
            )
        };
        blocking(work).await
    }
}

/// Does work with many files on a different thread, because it would stop the other tasks of the daemon.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        // The software never cancels this work. Thus, the only possible error is a defect of the software.
        Err(error) => Err(file(Path::new("server files"))(io::Error::other(error))),
    }
}

impl Origin {
    fn files(&self, downloads: &Path) -> Result<Vec<NewFile>, Error> {
        match self {
            Self::Mojang(_) => Ok(vec![NewFile {
                path: MOJANG_SERVER.into(),
                source: downloads.join(MOJANG_SERVER),
            }]),
            Self::Steam {
                installation,
                exclude,
            } => Ok(installation
                .files(exclude)?
                .into_iter()
                .map(|path| NewFile {
                    source: installation.directory.join(&path),
                    path,
                })
                .collect()),
        }
    }

    /// Makes sure that the source did not change during the copy.
    fn confirm(&self) -> Result<(), Error> {
        match self {
            // The software already verified the checksum.
            Self::Mojang(_) => Ok(()),
            Self::Steam { installation, .. } => installation.confirm(),
        }
    }
}

/// Finds a game in Steam, and its version.
async fn steam_game(
    app: u32,
    version_file: RelativePath,
) -> Result<(Installation, Version), Error> {
    blocking(move || {
        let installation = steam::find(&steam::roots()?, app)?;
        let version = steam_version(&installation, &version_file)?;
        Ok((installation, version))
    })
    .await
}

/// Reads the version of the game from its server program, because Steam knows only the number of the build.
fn steam_version(
    installation: &Installation,
    version_file: &RelativePath,
) -> Result<Version, Error> {
    let path = installation.directory.join(version_file.as_str());
    match steam::read(&path, MAX_PROGRAM_BYTES) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(SteamError::NoServer(version_file.to_string()).into())
        }
        result => program_version(&result.map_err(file(&path))?)
            .ok_or_else(|| SteamError::NoVersion(version_file.to_string()).into()),
    }
}

/// Replaces the server files. The other files in the directory stay, for example the world.
fn replace(
    directory: &ServerDirectory,
    release: &Release,
    files: &[NewFile],
    installed: Option<&InstalledFiles>,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<InstalledFiles, Error> {
    let names = files
        .iter()
        .map(|new| portable(&new.path))
        .collect::<Result<Vec<_>, _>>()?;
    // The software replaces a directory completely. Thus, a file that a hacked game server added there does not stay.
    let new: BTreeSet<_> = names.iter().map(|name| first_part(name)).collect();
    let is_world = |name: &str| {
        let mut world = release.world.iter();
        world.any(|path| first_part(path.as_str()).eq_ignore_ascii_case(name))
    };
    if let Some(name) = new.iter().find(|name| is_world(name)) {
        return Err(Error::WorldInTheWay((*name).to_owned()));
    }

    let staging = Staging::new(directory).map_err(file(staging::NAME.as_ref()))?;
    let sizes = files
        .iter()
        .map(|new| Some(fs::metadata(&new.source).ok()?.len()));
    let total = sizes.sum();
    let mut done = 0;
    let mut records = BTreeMap::new();
    for (new, name) in files.iter().zip(&names) {
        let source = File::open(&new.source).map_err(file(&new.source))?;
        let mut source = RecordingReader::new(source);
        staging
            .write(&new.path, &mut source)
            .map_err(file(&new.path))?;
        let record = source.finish();
        done += record.bytes();
        on_progress(Progress { done, total });
        records.insert(name.clone(), record);
    }
    if let Some(program) = &release.program {
        let path = Path::new(program.as_str());
        staging.make_program(path).map_err(file(path))?;
    }
    release.origin.confirm()?;

    let old = installed.into_iter().flat_map(|old| old.files.keys());
    let old: BTreeSet<_> = old.map(|name| first_part(name)).collect();
    for name in old.union(&new).filter(|name| !is_world(name)) {
        let path = Path::new(name);
        remove_if_present(directory, path).map_err(file(path))?;
    }
    for name in new {
        let path = Path::new(name);
        staging.put(path).map_err(file(path))?;
    }
    Ok(InstalledFiles {
        version: release.version.clone(),
        dependency: release.dependency,
        files: records,
    })
}

/// A relative path as text with the separator `/`. It is the same on each operating system.
fn portable(path: &Path) -> Result<String, Error> {
    let parts: Option<Vec<_>> = path.iter().map(|part| part.to_str()).collect();
    parts.map(|parts| parts.join("/")).ok_or_else(|| {
        let message = "the name contains characters that are not permitted";
        file(path)(io::Error::new(io::ErrorKind::InvalidFilename, message))
    })
}

fn first_part(path: &str) -> &str {
    path.split('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use gsm_core::config::Dns;
    use tempfile::TempDir;

    use super::*;
    use crate::{definitions, program_version, steam::tests::Steam};

    struct Test {
        steam: Steam,
        server: TempDir,
        downloads: TempDir,
        game: GameDefinition,
        platform: Platform,
    }

    impl Test {
        /// Terraria 1.4.6.2 in Steam, and an empty server directory.
        fn new() -> Self {
            let test = Self {
                steam: Steam::new(),
                server: tempfile::tempdir().unwrap(),
                downloads: tempfile::tempdir().unwrap(),
                game: definitions().unwrap().pop().unwrap(),
                platform: Platform::Linux,
            };
            test.set_version([1, 4, 6, 2]);
            let game = test.steam.game();
            for path in ["Content/Images/a.xnb", "lib64/libSDL2.so", "changelog.txt"] {
                let path = game.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "a").unwrap();
            }
            fs::write(game.join("TerrariaServer.bin.x86_64"), "program").unwrap();
            test
        }

        fn set_version(&self, version: [u16; 4]) {
            let program = program_version::tests::program(version);
            fs::write(self.steam.game().join("TerrariaServer.exe"), program).unwrap();
        }

        fn release(&self) -> Result<Release, Error> {
            let Source::SteamLibrary {
                app,
                exclude,
                version_file,
            } = &self.game.source
            else {
                panic!("the source is not Steam");
            };
            let installation = steam::find(&self.steam.roots(), *app)?;
            let version = steam_version(&installation, version_file)?;
            let exclude = exclude.clone();
            let origin = Origin::Steam {
                installation,
                exclude,
            };
            Release::new(&self.game, self.platform, version, None, origin)
        }

        fn install(&self, installed: Option<&InstalledFiles>) -> Result<InstalledFiles, Error> {
            self.install_release(&self.release()?, installed)
        }

        fn install_release(
            &self,
            release: &Release,
            installed: Option<&InstalledFiles>,
        ) -> Result<InstalledFiles, Error> {
            let client = HttpClient::new(Dns::System).unwrap();
            let sources = Sources::new(client, self.downloads.path().to_owned());
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(sources.install(release, self.server.path(), installed, |_| ()));
            // No temporary files stay.
            assert_eq!(fs::read_dir(self.downloads.path()).unwrap().count(), 0);
            assert!(!self.server.path().join(staging::NAME).exists());
            result
        }

        fn directory(&self) -> ServerDirectory {
            ServerDirectory::open(self.server.path()).unwrap()
        }

        /// The names in the server directory.
        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(self.server.path()).unwrap();
            let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        }

        fn write(&self, path: &str, contents: &str) {
            let path = self.server.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.server.path().join(path)).unwrap()
        }
    }

    const SERVER_FILES: [&str; 4] = [
        "TerrariaServer.bin.x86_64",
        "TerrariaServer.exe",
        "changelog.txt",
        "lib64",
    ];

    #[test]
    fn installs_the_server_of_the_user() {
        let test = Test::new();
        let release = test.release().unwrap();
        assert_eq!(release.version().to_string(), "1.4.6.2");
        assert_eq!(release.dependency(), None);
        let installed = test.install(None).unwrap();
        assert_eq!(installed.version(), release.version());
        assert_eq!(installed.dependency(), None);
        // The pictures and the sounds are not there.
        assert_eq!(test.names(), SERVER_FILES);
        assert_eq!(test.read("TerrariaServer.bin.x86_64"), "program");
        installed.verify(&test.directory()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (name, mode) in [(SERVER_FILES[0], 0o700), (SERVER_FILES[2], 0o600)] {
                let file = fs::metadata(test.server.path().join(name)).unwrap();
                assert_eq!(file.permissions().mode() & 0o777, mode, "{name}");
            }
        }
    }

    #[test]
    fn an_update_replaces_the_server_files_and_not_the_other_files() {
        let test = Test::new();
        let old = test.install(None).unwrap();
        test.write("worlds/world.wld", "world");
        test.write("manager-config.txt", "port=7777");
        test.write("lib64/added-by-the-server.so", "hacked");
        test.write("changelog.txt", "hacked");

        test.set_version([1, 4, 7, 0]);
        let game = test.steam.game();
        fs::remove_file(game.join("changelog.txt")).unwrap();
        fs::write(game.join("new.txt"), "new").unwrap();
        test.steam.set_state(4, "2");

        let new = test.install(Some(&old)).unwrap();
        assert_eq!(new.version().to_string(), "1.4.7");
        let names = [
            "TerrariaServer.bin.x86_64",
            "TerrariaServer.exe",
            "lib64",
            "manager-config.txt",
            "new.txt",
            "worlds",
        ];
        assert_eq!(test.names(), names);
        assert_eq!(test.read("worlds/world.wld"), "world");
        assert!(
            !test
                .server
                .path()
                .join("lib64/added-by-the-server.so")
                .exists()
        );
        new.verify(&test.directory()).unwrap();
        assert!(old.verify(&test.directory()).is_err());
    }

    #[test]
    fn a_new_installation_corrects_changed_files() {
        let test = Test::new();
        let installed = test.install(None).unwrap();
        test.write("TerrariaServer.exe", "hacked");
        assert!(installed.verify(&test.directory()).is_err());
        let again = test.install(Some(&installed)).unwrap();
        assert_eq!(again, installed);
        again.verify(&test.directory()).unwrap();
    }

    #[test]
    fn refuses_an_older_version() {
        let test = Test::new();
        let installed = test.install(None).unwrap();
        test.set_version([1, 4, 4, 9]);
        let error = test.install(Some(&installed)).unwrap_err();
        assert!(matches!(error, Error::OlderVersion { .. }), "{error}");
        installed.verify(&test.directory()).unwrap();
    }

    #[test]
    fn a_failure_changes_nothing() {
        let test = Test::new();
        let installed = test.install(None).unwrap();
        test.write("worlds/world.wld", "world");
        test.set_version([1, 4, 7, 0]);
        let release = test.release().unwrap();

        // Steam started an update after the software found the version.
        for (state, build) in [(1026, "1"), (4, "2")] {
            test.steam.set_state(state, build);
            let error = test.install_release(&release, Some(&installed));
            let error = error.unwrap_err();
            assert!(
                matches!(error, Error::Steam(SteamError::NotReady)),
                "{error}"
            );
        }
        test.steam.set_state(4, "1");
        // The new files can never replace the world. The game also finds a different spelling on Windows.
        for name in ["worlds", "Worlds"] {
            let path = test.steam.game().join(name);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("world.wld"), "example").unwrap();
            let error = test.install_release(&release, Some(&installed));
            assert!(matches!(error, Err(Error::WorldInTheWay(found)) if found == name));
            fs::remove_dir_all(path).unwrap();
        }
        assert_eq!(test.read("worlds/world.wld"), "world");
        installed.verify(&test.directory()).unwrap();
        assert!(test.install_release(&release, Some(&installed)).is_ok());
    }

    #[test]
    fn a_record_with_the_world_does_not_delete_the_world() {
        let test = Test::new();
        let mut installed = test.install(None).unwrap();
        test.write("worlds/world.wld", "world");
        let record = installed.files["changelog.txt"].clone();
        let files = &mut installed.files;
        files.insert("worlds/world.wld".to_owned(), record);
        test.install(Some(&installed)).unwrap();
        assert_eq!(test.read("worlds/world.wld"), "world");
    }

    #[test]
    fn tells_the_user_what_is_missing() {
        let mut test = Test::new();
        // The version for Windows on Linux, because of Proton.
        fs::remove_file(test.steam.game().join("TerrariaServer.bin.x86_64")).unwrap();
        let error = test.release().unwrap_err();
        let name = "TerrariaServer.bin.x86_64".to_owned();
        assert!(matches!(error, Error::Steam(SteamError::NoServer(found)) if found == name));
        // Windows needs a dependency.
        test.platform = Platform::Windows;
        let release = test.release().unwrap();
        assert_eq!(release.dependency(), Some(Dependency::Xna));

        let program = test.steam.game().join("TerrariaServer.exe");
        fs::write(&program, "MZ").unwrap();
        let error = test.release().unwrap_err();
        assert!(matches!(error, Error::Steam(SteamError::NoVersion(_))));
        fs::remove_file(program).unwrap();
        let error = test.release().unwrap_err();
        assert!(matches!(error, Error::Steam(SteamError::NoServer(_))));
        test.game.start.clear();
        test.set_version([1, 4, 6, 2]);
        let error = test.release().unwrap_err();
        assert!(matches!(error, Error::PlatformNotSupported));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_server_directory_does_not_change_other_files() {
        let test = Test::new();
        let installed = test.install(None).unwrap();
        let user = tempfile::tempdir().unwrap();
        let secret = user.path().join("libSDL2.so");
        fs::write(&secret, "private").unwrap();
        // A hacked game server replaced its files with links.
        fs::remove_dir_all(test.server.path().join("lib64")).unwrap();
        fs::remove_file(test.server.path().join("changelog.txt")).unwrap();
        for (target, name) in [
            (user.path(), "lib64"),
            (&secret, "changelog.txt"),
            (user.path(), staging::NAME),
        ] {
            std::os::unix::fs::symlink(target, test.server.path().join(name)).unwrap();
        }
        assert!(installed.verify(&test.directory()).is_err());
        let again = test.install(Some(&installed)).unwrap();
        again.verify(&test.directory()).unwrap();
        assert_eq!(fs::read_to_string(secret).unwrap(), "private");
        assert_eq!(fs::read_dir(user.path()).unwrap().count(), 1);
    }
}
