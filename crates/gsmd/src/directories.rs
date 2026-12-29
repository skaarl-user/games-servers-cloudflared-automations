//! The directories of the daemon. The table is in `docs/architecture/README.md`.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use gsm_core::config::ServerName;
use gsm_os::private;

/// The working name of the product in the paths.
pub(crate) const PRODUCT: &str = "gsm";

/// The directories for the game servers, their backups, and the private data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Directories {
    /// It contains `servers` and `backups`.
    data: PathBuf,
    /// Passwords, records, and logs. No game server can read them.
    state: PathBuf,
}

impl Directories {
    /// Finds the directories. `variable` supplies the environment variables.
    #[cfg(windows)]
    pub(crate) fn from_environment(
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, String> {
        let name = "LOCALAPPDATA";
        let data = absolute(variable(name))
            .ok_or_else(|| no_directory(name))?
            .join(PRODUCT);
        Ok(Self {
            state: data.join("state"),
            data,
        })
    }

    /// Finds the directories. `variable` supplies the environment variables.
    ///
    /// The XDG specification ignores a relative path.
    #[cfg(not(windows))]
    pub(crate) fn from_environment(
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, String> {
        let directory = |name: &str, default: &str| {
            absolute(variable(name))
                .or_else(|| absolute(variable("HOME")).map(|home| home.join(default)))
                .map(|path| path.join(PRODUCT))
                .ok_or_else(|| no_directory("HOME"))
        };
        Ok(Self {
            data: directory("XDG_DATA_HOME", ".local/share")?,
            state: directory("XDG_STATE_HOME", ".local/state")?,
        })
    }

    /// Makes the private directories, and deletes the downloads that an earlier daemon left.
    pub(crate) fn prepare(&self) -> io::Result<()> {
        private::create_directory(&self.state)?;
        match fs::remove_dir_all(self.downloads()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        private::create_directory(&self.downloads())
    }

    /// The private data of the software.
    pub(crate) fn state(&self) -> &Path {
        &self.state
    }

    /// The incomplete downloads. The software deletes them at each start.
    pub(crate) fn downloads(&self) -> PathBuf {
        self.state.join("downloads")
    }

    /// The only directory that the game server can use.
    pub(crate) fn server(&self, server: &ServerName) -> PathBuf {
        self.data.join("servers").join(server.as_str())
    }

    /// The backups of one server.
    pub(crate) fn backups(&self, server: &ServerName) -> PathBuf {
        self.data.join("backups").join(server.as_str())
    }

    /// The private data for one server.
    pub(crate) fn records(&self, server: &ServerName) -> PathBuf {
        self.state.join("servers").join(server.as_str())
    }
}

/// The path in an environment variable, if it is absolute.
pub(crate) fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

pub(crate) fn no_directory(variable: &str) -> String {
    format!(
        "The software cannot find its directories. \
         Set the environment variable `{variable}` to an absolute path."
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The directories of a test.
    pub(crate) fn directories(root: &Path) -> Directories {
        Directories {
            data: root.join("data"),
            state: root.join("state"),
        }
    }

    #[test]
    fn deletes_the_old_downloads() {
        let root = tempfile::tempdir().unwrap();
        let directories = directories(root.path());
        directories.prepare().unwrap();
        fs::create_dir(directories.downloads().join("server-1")).unwrap();
        fs::write(directories.state().join("file"), "").unwrap();
        directories.prepare().unwrap();
        assert_eq!(fs::read_dir(directories.downloads()).unwrap().count(), 0);
        assert!(directories.state().join("file").exists());
    }

    #[cfg(windows)]
    #[test]
    fn finds_the_directories_of_windows() {
        let found = Directories::from_environment(|_| Some(r"C:\Users\a\AppData\Local".into()));
        let server = ServerName::try_from("a".to_owned()).unwrap();
        assert_eq!(
            found.unwrap().server(&server),
            Path::new(r"C:\Users\a\AppData\Local\gsm\servers\a")
        );
        for value in [None, Some(OsString::from("relative"))] {
            assert!(Directories::from_environment(|_| value.clone()).is_err());
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_directories_of_linux() {
        let find = |data: Option<&str>, home: Option<&str>| {
            Directories::from_environment(|name| match name {
                "XDG_DATA_HOME" => data.map(OsString::from),
                "HOME" => home.map(OsString::from),
                _ => None,
            })
        };
        let server = ServerName::try_from("a".to_owned()).unwrap();
        let found = find(Some("/x"), Some("/home/a")).unwrap();
        assert_eq!(found.server(&server), Path::new("/x/gsm/servers/a"));
        assert_eq!(found.state(), Path::new("/home/a/.local/state/gsm"));
        let found = find(Some("relative"), Some("/home/a")).unwrap();
        assert_eq!(
            found.backups(&server),
            Path::new("/home/a/.local/share/gsm/backups/a")
        );
        assert!(find(None, None).is_err());
    }
}
