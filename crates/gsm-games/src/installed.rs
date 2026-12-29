use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::Path,
};

use aws_lc_rs::digest::{Context, SHA256};
use gsm_core::{dependency::Dependency, game::Version};
use gsm_os::{private, server_directory::ServerDirectory};
use serde::{Deserialize, Serialize};

use crate::{Error, error::file, steam};

/// The record of the largest game is much smaller.
const MAX_RECORD_BYTES: u64 = 16 * 1024 * 1024;

/// The server files that the software installed for one game server.
///
/// Keep this record in a private directory, because a hacked game server must not change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledFiles {
    pub(crate) version: Version,
    pub(crate) dependency: Option<Dependency>,
    /// The key is the path in the server directory, with the separator `/`.
    pub(crate) files: BTreeMap<String, FileRecord>,
}

/// The contents of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileRecord {
    bytes: u64,
    sha256: String,
}

impl InstalledFiles {
    /// The version of the server. The players need the same version of the game.
    #[must_use]
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The program of a different vendor that this server needs, for example Java 25.
    #[must_use]
    pub fn dependency(&self) -> Option<Dependency> {
        self.dependency
    }

    /// Reads a record. `None` if the file does not exist.
    ///
    /// # Errors
    ///
    /// The software cannot read the file, or its contents are not correct.
    pub fn load(path: &Path) -> Result<Option<Self>, Error> {
        let data = match steam::read(path, MAX_RECORD_BYTES) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result.map_err(file(path))?,
        };
        serde_json::from_slice(&data)
            .map(Some)
            .map_err(|error| file(path)(error.into()))
    }

    /// Writes the record into a directory that [`private::create_directory`] made.
    ///
    /// # Errors
    ///
    /// The software cannot write the file. The old record then does not change.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        serde_json::to_vec(self)
            .map_err(io::Error::from)
            .and_then(|data| private::write(path, &data))
            .map_err(file(path))
    }

    /// Makes sure that the server files are the installed files. The daemon must do this before each start.
    ///
    /// # Errors
    ///
    /// A file is absent or different. Do not start the server then.
    pub fn verify(&self, directory: &ServerDirectory) -> Result<(), Error> {
        for (path, record) in &self.files {
            let same = directory.open_file(Path::new(path)).and_then(|file| {
                // A file with a different size needs no hash. It could be very large.
                Ok(file.metadata()?.len() == record.bytes && FileRecord::of(file)? == *record)
            });
            match same {
                Ok(true) => {}
                Ok(false) => return Err(Error::FileChanged(path.clone())),
                // The file is absent, or a link is in its place.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound
                            | io::ErrorKind::InvalidData
                            | io::ErrorKind::IsADirectory
                    ) =>
                {
                    return Err(Error::FileChanged(path.clone()));
                }
                Err(error) => return Err(file(Path::new(path))(error)),
            }
        }
        Ok(())
    }
}

impl FileRecord {
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    fn of(source: impl Read) -> io::Result<Self> {
        let mut reader = RecordingReader::new(source);
        io::copy(&mut reader, &mut io::sink())?;
        Ok(reader.finish())
    }
}

/// Calculates the record of the data that a different function reads.
pub(crate) struct RecordingReader<R> {
    source: R,
    bytes: u64,
    hash: Context,
}

impl<R: Read> RecordingReader<R> {
    pub(crate) fn new(source: R) -> Self {
        Self {
            source,
            bytes: 0,
            hash: Context::new(&SHA256),
        }
    }

    pub(crate) fn finish(self) -> FileRecord {
        let hash = self.hash.finish();
        FileRecord {
            bytes: self.bytes,
            sha256: hash
                .as_ref()
                .iter()
                .flat_map(|byte| [byte >> 4, byte & 0xf])
                .filter_map(|digit| char::from_digit(digit.into(), 16))
                .collect(),
        }
    }
}

impl<R: Read> Read for RecordingReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = self.source.read(buffer)?;
        self.hash.update(&buffer[..size]);
        self.bytes += size as u64;
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const FILE: &str = "lib/server.bin";

    /// A server directory with one server file and its record.
    fn installed(root: &Path) -> (ServerDirectory, InstalledFiles) {
        fs::create_dir(root.join("lib")).unwrap();
        fs::write(root.join(FILE), "abc").unwrap();
        let record = FileRecord::of(&b"abc"[..]).unwrap();
        let files = InstalledFiles {
            version: "1.4.6.2".parse().unwrap(),
            dependency: Some(Dependency::Java { version: 25 }),
            files: BTreeMap::from([(FILE.to_owned(), record)]),
        };
        (ServerDirectory::open(root).unwrap(), files)
    }

    #[test]
    fn calculates_the_published_hash() {
        // The example of the standard FIPS 180-2.
        let record = FileRecord::of(&b"abc"[..]).unwrap();
        assert_eq!(record.bytes, 3);
        assert_eq!(
            record.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn keeps_the_record_in_a_file() {
        let (root, records) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (_, files) = installed(root.path());
        let path = records.path().join("installed.json");
        assert_eq!(InstalledFiles::load(&path).unwrap(), None);
        files.save(&path).unwrap();
        assert_eq!(InstalledFiles::load(&path).unwrap(), Some(files));

        let text = fs::read_to_string(&path).unwrap();
        for incorrect in ["", "{}", &text.replacen('{', r#"{"a":1,"#, 1)] {
            fs::write(&path, incorrect).unwrap();
            assert!(InstalledFiles::load(&path).is_err(), "{incorrect}");
        }
    }

    #[test]
    fn accepts_only_the_installed_files() {
        let root = tempfile::tempdir().unwrap();
        let (directory, files) = installed(root.path());
        let path = root.path().join(FILE);
        files.verify(&directory).unwrap();
        // The server makes more files, and this is correct.
        fs::write(root.path().join("log.txt"), "a").unwrap();
        files.verify(&directory).unwrap();

        let is_refused = || {
            let error = files.verify(&directory).unwrap_err();
            matches!(error, Error::FileChanged(path) if path == FILE)
        };
        for changed in ["abd", "abcd", ""] {
            fs::write(&path, changed).unwrap();
            assert!(is_refused(), "{changed}");
        }
        fs::remove_file(&path).unwrap();
        assert!(is_refused());
        fs::create_dir(&path).unwrap();
        assert!(is_refused());
        fs::remove_dir_all(root.path().join("lib")).unwrap();
        assert!(is_refused());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_link_to_a_correct_file() {
        let root = tempfile::tempdir().unwrap();
        let (directory, files) = installed(root.path());
        let path = root.path().join(FILE);
        let copy = root.path().join("copy");
        fs::rename(&path, &copy).unwrap();
        std::os::unix::fs::symlink(&copy, &path).unwrap();
        let error = files.verify(&directory).unwrap_err();
        assert!(matches!(error, Error::FileChanged(_)), "{error}");
    }
}
