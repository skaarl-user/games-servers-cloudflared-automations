//! A directory for new files in the directory of a game server.
//!
//! The new files get the rights of the server directory. When they are complete, the software moves them to their location.
//! Thus, a full disk or a different failure does not damage the old files.

use std::{
    io,
    path::{Path, PathBuf},
};

use gsm_os::server_directory::ServerDirectory;

/// The name of the directory. No game uses it.
pub(crate) const NAME: &str = ".new-files";

/// The directory for new files. The software deletes it at the end.
#[derive(Debug)]
pub(crate) struct Staging<'a> {
    directory: &'a ServerDirectory,
}

impl<'a> Staging<'a> {
    /// Makes an empty directory. An old one can exist after a power failure, or a hacked game server made it.
    pub(crate) fn new(directory: &'a ServerDirectory) -> io::Result<Self> {
        remove_if_present(directory, Path::new(NAME))?;
        directory.create_directory(Path::new(NAME))?;
        Ok(Self { directory })
    }

    /// Writes a new file. `path` is its future path in the server directory.
    pub(crate) fn write(&self, path: &Path, contents: &mut dyn io::Read) -> io::Result<()> {
        let path = new(path);
        if let Some(parent) = path.parent() {
            self.directory.create_directory(parent)?;
        }
        self.directory.write_from(&path, contents)
    }

    /// Permits the operating system to start a new file.
    pub(crate) fn make_program(&self, path: &Path) -> io::Result<()> {
        self.directory.make_program(&new(path))
    }

    /// Moves a new file or directory to its location. Nothing must be there.
    pub(crate) fn put(&self, name: &Path) -> io::Result<()> {
        self.directory.rename(&new(name), name)
    }
}

impl Drop for Staging<'_> {
    fn drop(&mut self) {
        // The next use deletes the directory if this fails.
        let _ = self.directory.remove(Path::new(NAME));
    }
}

fn new(path: &Path) -> PathBuf {
    Path::new(NAME).join(path)
}

/// Deletes a file or a directory in the server directory. It is not an error if nothing is there.
pub(crate) fn remove_if_present(directory: &ServerDirectory, path: &Path) -> io::Result<()> {
    match directory.remove(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
