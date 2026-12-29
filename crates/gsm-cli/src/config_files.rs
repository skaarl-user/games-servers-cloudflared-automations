//! Reads the override files from the two configuration directories.
//!
//! The rules for the paths and the values are in `gsm_core::config`.

use std::{
    error::Error,
    ffi::OsString,
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use gsm_core::config::{Layer, SourceFile, is_override_file};

/// The working name of the product in the paths.
const PRODUCT: &str = "gsm";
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
    ) -> Result<Self, ReadError> {
        let directory = |name: &'static str| {
            absolute(variable(name))
                .map(|path| path.join(PRODUCT).join("config"))
                .ok_or(ReadError::NoDirectory(name))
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
    ) -> Result<Self, ReadError> {
        let user = absolute(variable("XDG_CONFIG_HOME"))
            .or_else(|| absolute(variable("HOME")).map(|home| home.join(".config")))
            .ok_or(ReadError::NoDirectory("HOME"))?;
        Ok(Self {
            computer: Path::new("/etc").join(PRODUCT),
            user: user.join(PRODUCT),
        })
    }

    /// Reads all override files. A directory that does not exist contains no files.
    pub(crate) fn read(&self) -> Result<Vec<SourceFile>, ReadError> {
        let mut files = Vec::new();
        for (layer, directory) in [(Layer::Computer, &self.computer), (Layer::User, &self.user)] {
            collect(layer, directory, "", MAX_DEPTH, &mut files)?;
        }
        Ok(files)
    }
}

/// The software cannot read the configuration.
#[derive(Debug)]
pub(crate) enum ReadError {
    /// An environment variable is missing, or it does not contain an absolute path.
    NoDirectory(&'static str),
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
            Self::NoDirectory(name) => write!(
                formatter,
                "The software cannot find the configuration directory. \
                 Set the environment variable `{name}` to an absolute path."
            ),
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

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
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
