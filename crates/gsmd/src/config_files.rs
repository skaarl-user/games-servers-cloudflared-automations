//! Reads the override files from the two configuration directories, and changes the files of the clients.
//!
//! The rules for the paths and the values are in `gsm_core::config`.

use std::{
    error::Error,
    ffi::OsString,
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use gsm_core::{
    config::{
        ClientValue, ConfigError, Layer, Resolved, ServerName, SourceFile, is_override_file,
        resolve,
    },
    game::GameDefinition,
};
use gsm_os::private;

use crate::directories::{PRODUCT, absolute, no_directory};

/// A configuration file is small. This limit prevents too much memory use.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// One directory more than the permitted formats. Thus, a file that is too deep gives an error.
const MAX_DEPTH: usize = 3;

/// The two directories that can contain override files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigDirectories {
    computer: PathBuf,
    user: PathBuf,
}

impl ConfigDirectories {
    /// Finds the directories. `variable` supplies the environment variables.
    #[cfg(windows)]
    pub(crate) fn from_environment(
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, String> {
        let directory = |name: &'static str| {
            absolute(variable(name))
                .map(|path| path.join(PRODUCT).join("config"))
                .ok_or_else(|| no_directory(name))
        };
        Ok(Self {
            computer: directory("ProgramData")?,
            user: directory("APPDATA")?,
        })
    }

    /// Finds the directories. `variable` supplies the environment variables.
    ///
    /// The XDG specification ignores a relative path in `XDG_CONFIG_HOME`.
    #[cfg(not(windows))]
    pub(crate) fn from_environment(
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, String> {
        let user = absolute(variable("XDG_CONFIG_HOME"))
            .or_else(|| absolute(variable("HOME")).map(|home| home.join(".config")))
            .ok_or_else(|| no_directory("HOME"))?;
        Ok(Self {
            computer: Path::new("/etc").join(PRODUCT),
            user: user.join(PRODUCT),
        })
    }

    /// Reads and examines the full configuration.
    pub(crate) fn load(&self, games: &[GameDefinition]) -> Result<Resolved, String> {
        let files = self.read().map_err(|error| error.to_string())?;
        resolve(files, games).map_err(|errors| describe(&errors))
    }

    /// Changes a file that the daemon writes for its clients. `change` gets the present contents.
    ///
    /// The function first examines the full new configuration. If it is not correct, the file does not change.
    pub(crate) fn change(
        &self,
        relative_path: &str,
        games: &[GameDefinition],
        change: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Resolved, String> {
        let mut files = self.read().map_err(|error| error.to_string())?;
        let is_file = |file: &&mut SourceFile| {
            file.layer == Layer::User && file.relative_path == relative_path
        };
        // The separator `/` is also correct on Windows.
        let path = self.user.join(relative_path);
        let old = files.iter_mut().find(is_file);
        let text = change(old.as_ref().map_or("", |file| &file.text))?;
        if let Some(old) = old {
            old.text.clone_from(&text);
        } else {
            files.push(SourceFile {
                layer: Layer::User,
                relative_path: relative_path.to_owned(),
                display_path: path.display().to_string(),
                text: text.clone(),
            });
        }
        let resolved = resolve(files, games).map_err(|errors| describe(&errors))?;
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| private::write(&path, text.as_bytes()))
            .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
        Ok(resolved)
    }

    /// Deletes the settings of a server that the daemon wrote. The files of the user stay.
    pub(crate) fn remove_server(&self, server: &ServerName) -> io::Result<()> {
        let path = self.user.join(ClientValue::server_file(server));
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        if let Some(directory) = path.parent() {
            // The directory stays if it contains a file of the user.
            let _ = fs::remove_dir(directory);
        }
        Ok(())
    }

    /// Reads all override files. A directory that does not exist contains no files.
    fn read(&self) -> Result<Vec<SourceFile>, ReadError> {
        let mut files = Vec::new();
        for (layer, directory) in [(Layer::Computer, &self.computer), (Layer::User, &self.user)] {
            collect(layer, directory, "", MAX_DEPTH, &mut files)?;
        }
        Ok(files)
    }
}

/// The software cannot read the configuration.
#[derive(Debug)]
enum ReadError {
    /// The operating system refused an operation.
    Io(PathBuf, io::Error),
    /// The file name is not valid Unicode.
    Name(PathBuf),
    /// The path is not a normal file.
    NotAFile(PathBuf),
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge(PathBuf),
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, error) => write!(formatter, "Cannot read {}: {error}", path.display()),
            Self::Name(path) => write!(
                formatter,
                "The file name {} contains characters that are not permitted. Change the name.",
                path.display()
            ),
            Self::NotAFile(path) => write!(
                formatter,
                "{} is not a normal file. Remove it or change its name.",
                path.display()
            ),
            Self::TooLarge(path) => write!(
                formatter,
                "{} is too large. The maximum size is {MAX_FILE_BYTES} bytes.",
                path.display()
            ),
        }
    }
}

impl Error for ReadError {}

fn describe(errors: &[ConfigError]) -> String {
    let lines: Vec<_> = errors.iter().map(ToString::to_string).collect();
    format!(
        "The configuration is not correct. Correct these values:\n  {}",
        lines.join("\n  ")
    )
}

/// Adds the override files of one directory and its subdirectories to `files`.
fn collect(
    layer: Layer,
    directory: &Path,
    relative: &str,
    depth: usize,
    files: &mut Vec<SourceFile>,
) -> Result<(), ReadError> {
    let failed = |error| ReadError::Io(directory.to_owned(), error);
    let entries = match fs::read_dir(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result.map_err(failed)?,
    };
    for entry in entries {
        let path = entry.map_err(failed)?.path();
        let name = path.file_name().unwrap_or_default();
        let name = name.to_str().ok_or_else(|| ReadError::Name(path.clone()))?;
        let relative_path = format!("{relative}{name}");
        if is_override_file(name) {
            files.push(SourceFile {
                layer,
                relative_path,
                display_path: path.display().to_string(),
                text: read_text(&path)?,
            });
        // `is_dir` follows links, because some users keep their settings in a different directory.
        } else if depth > 0 && path.is_dir() {
            collect(layer, &path, &format!("{relative_path}/"), depth - 1, files)?;
        }
    }
    Ok(())
}

fn read_text(path: &Path) -> Result<String, ReadError> {
    let failed = |error| ReadError::Io(path.to_owned(), error);
    // Examine the type before the software opens the file, because a pipe can stop the program.
    if !fs::metadata(path).map_err(failed)?.is_file() {
        return Err(ReadError::NotAFile(path.to_owned()));
    }
    let mut text = String::new();
    let size = fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text))
        .map_err(failed)?;
    if u64::try_from(size).is_ok_and(|size| size <= MAX_FILE_BYTES) {
        Ok(text)
    } else {
        Err(ReadError::TooLarge(path.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, contents: impl AsRef<[u8]>) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn directories(root: &Path) -> ConfigDirectories {
        ConfigDirectories {
            computer: root.join("computer"),
            user: root.join("user"),
        }
    }

    fn read(root: &Path) -> Result<Vec<SourceFile>, ReadError> {
        let mut files = directories(root).read()?;
        files.sort_by(|a, b| (a.layer, &a.relative_path).cmp(&(b.layer, &b.relative_path)));
        Ok(files)
    }

    fn games() -> Vec<GameDefinition> {
        gsm_games::definitions().unwrap()
    }

    #[test]
    fn changes_only_the_file_of_the_clients() {
        let root = tempfile::tempdir().unwrap();
        let directories = directories(root.path());
        let survival = ServerName::try_from("survival".to_owned()).unwrap();
        let file = ClientValue::server_file(&survival);
        let value = |key: &str| ClientValue::find(key).unwrap();
        let change = |key: &str, new: toml::Value| {
            directories.change(&file, &games(), |text| value(key).set(text, &new))
        };
        change("servers.survival.game", "terraria".into()).unwrap();
        let path = "user/servers.d/survival.d/60-local.conf";
        write(root.path(), path, "port = 7000");
        let resolved = change("servers.survival.memory_mib", 4096.into()).unwrap();
        let server = &resolved.config().servers[&survival];
        assert_eq!((server.memory_mib.get(), server.port.get()), (4096, 7000));

        // An incorrect value does not change the file.
        let before = fs::read(root.path().join("user").join(&file)).unwrap();
        let error = change("servers.survival.memory_mib", 1.into()).unwrap_err();
        assert!(error.contains("50-gui.conf"), "{error}");
        assert!(change("servers.survival.unknown", 1.into()).is_err());
        assert_eq!(
            fs::read(root.path().join("user").join(&file)).unwrap(),
            before
        );
        assert_eq!(read(root.path()).unwrap().len(), 2);

        directories.remove_server(&survival).unwrap();
        directories.remove_server(&survival).unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join(path)).unwrap(),
            "port = 7000"
        );
        fs::remove_file(root.path().join(path)).unwrap();
        directories.remove_server(&survival).unwrap();
        assert!(!root.path().join("user/servers.d/survival.d").exists());
    }

    #[test]
    fn a_missing_directory_contains_no_files() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(read(root.path()).unwrap(), []);
    }

    #[test]
    fn reads_the_override_files_of_the_two_directories() {
        let root = tempfile::tempdir().unwrap();
        write(
            root.path(),
            "computer/addons.d/10-installer.conf",
            "selected = []",
        );
        write(
            root.path(),
            "user/servers.d/a.d/50-gui.conf",
            "game = 'terraria'",
        );
        write(
            root.path(),
            "user/servers.d/a.d/50-gui.conf~",
            "an old copy",
        );
        write(root.path(), "user/notes.txt", "a note");
        let files = read(root.path()).unwrap();
        let found: Vec<_> = files
            .iter()
            .map(|file| (file.layer, file.relative_path.as_str(), file.text.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (
                    Layer::Computer,
                    "addons.d/10-installer.conf",
                    "selected = []"
                ),
                (
                    Layer::User,
                    "servers.d/a.d/50-gui.conf",
                    "game = 'terraria'"
                ),
            ]
        );
        let path = root
            .path()
            .join("computer")
            .join("addons.d")
            .join("10-installer.conf");
        assert_eq!(files[0].display_path, path.display().to_string());
    }

    #[test]
    fn a_file_in_an_incorrect_directory_is_not_ignored() {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "user/50-a.conf",
            "user/daemon/50-a.conf",
            "user/a.d/b.d/c.d/50-a.conf",
        ] {
            write(root.path(), path, "");
        }
        let files = read(root.path()).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(gsm_core::config::resolve(files, &[]).unwrap_err().len(), 3);
    }

    #[test]
    fn rejects_a_file_that_is_too_large() {
        let root = tempfile::tempdir().unwrap();
        let limit = usize::try_from(MAX_FILE_BYTES).unwrap();
        write(root.path(), "user/daemon.d/50-a.conf", vec![b'#'; limit]);
        assert_eq!(read(root.path()).unwrap().len(), 1);
        write(
            root.path(),
            "user/daemon.d/50-a.conf",
            vec![b'#'; limit + 1],
        );
        assert!(matches!(read(root.path()), Err(ReadError::TooLarge(_))));
    }

    #[test]
    fn rejects_text_that_is_not_utf_8() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "user/daemon.d/50-a.conf", b"\xff\xfe");
        assert!(matches!(read(root.path()), Err(ReadError::Io(..))));
    }

    #[test]
    fn rejects_a_directory_with_the_name_of_a_file() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("user/daemon.d/50-a.conf")).unwrap();
        assert!(matches!(read(root.path()), Err(ReadError::NotAFile(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_its_own_directory_does_not_stop_the_program() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "user/daemon.d/50-a.conf", "");
        std::os::unix::fs::symlink(root.path().join("user"), root.path().join("user/loop"))
            .unwrap();
        assert!(read(root.path()).unwrap().len() < 5);
    }

    #[cfg(windows)]
    #[test]
    fn finds_the_directories_of_windows() {
        let variable = |name: &str| match name {
            "ProgramData" => Some(OsString::from(r"C:\ProgramData")),
            "APPDATA" => Some(OsString::from(r"C:\Users\a\AppData\Roaming")),
            _ => None,
        };
        let found = ConfigDirectories::from_environment(variable).unwrap();
        assert_eq!(found.computer, Path::new(r"C:\ProgramData\gsm\config"));
        assert_eq!(
            found.user,
            Path::new(r"C:\Users\a\AppData\Roaming\gsm\config")
        );
        for value in [None, Some(OsString::from("relative"))] {
            assert!(ConfigDirectories::from_environment(|_| value.clone()).is_err());
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_directories_of_linux() {
        let find = |xdg: Option<&str>, home: Option<&str>| {
            ConfigDirectories::from_environment(|name| match name {
                "XDG_CONFIG_HOME" => xdg.map(OsString::from),
                "HOME" => home.map(OsString::from),
                _ => None,
            })
        };
        let found = find(Some("/x"), Some("/home/a")).unwrap();
        assert_eq!(found.computer, Path::new("/etc/gsm"));
        assert_eq!(found.user, Path::new("/x/gsm"));
        for xdg in [None, Some("relative"), Some("")] {
            let found = find(xdg, Some("/home/a")).unwrap();
            assert_eq!(found.user, Path::new("/home/a/.config/gsm"));
        }
        assert!(find(None, None).is_err());
    }
}
