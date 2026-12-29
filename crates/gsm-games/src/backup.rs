use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gsm_core::game::{GameDefinition, RelativePath, Version};
use gsm_os::{private, server_directory::ServerDirectory};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::staging::Staging;

/// The number of backups that the software keeps for each server.
pub const MAX_BACKUPS: usize = 5;
/// A hacked game server can make a file that seems to be much larger than the disk. These limits stop such a backup.
const LIMITS: Limits = Limits {
    bytes: 256 * 1024 * 1024 * 1024,
    files: 1_000_000,
};
const TEMPORARY: &str = ".backup-";

/// The backups of one game server. They are outside the isolation, so a hacked game server cannot change them.
#[derive(Debug, Clone)]
pub struct Backups {
    directory: PathBuf,
}

/// A copy of the worlds of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    path: PathBuf,
    /// Milliseconds after 1970. No two backups of a server have the same number.
    number: u64,
    version: Version,
    bytes: u64,
}

/// The software cannot make or restore a backup.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BackupError {
    /// The world contains an object that the software does not copy, or it is too large.
    #[error("the software cannot copy the world: {0}")]
    World(io::Error),
    /// The software cannot use the directory of the backups.
    #[error("the software cannot use the backup `{}`: {source}", path.display())]
    Backup {
        /// The file or the directory.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
    /// The backup is damaged, or a different program made it.
    #[error("the backup `{}` is not correct: {cause}. The world did not change", path.display())]
    Damaged {
        /// The file.
        path: PathBuf,
        /// The technical cause.
        cause: String,
    },
    /// The server is too old for the world in the backup.
    #[error(
        "the backup is from version {backup}, but the server has version {server}. \
         An older server can damage the world. Update the server first"
    )]
    NewerWorld {
        /// The version of the server when the software made the backup.
        backup: Version,
        /// The version of the server now.
        server: Version,
    },
    /// The software cannot write the restored world.
    #[error("the software cannot restore the world: {source}. Your last world is in the server directory{}", in_directory(replaced.as_deref()))]
    Restore {
        /// The directory in the server directory with the world before the restoration, if the software moved it.
        replaced: Option<PathBuf>,
        /// The error of the operating system.
        source: io::Error,
    },
}

fn in_directory(replaced: Option<&Path>) -> String {
    replaced.map_or_else(String::new, |path| {
        format!(", in the directory `{}`", path.display())
    })
}

impl Backup {
    /// The time when the software made the backup.
    #[must_use]
    pub fn time(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.number)
    }

    /// The version of the server when the software made the backup.
    #[must_use]
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The size of the backup file.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The file. It is a usual `.zip` file, so the user can also open it with a different program.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the data of a backup from its file name. `None` if the name has a different format.
    fn from_path(path: PathBuf) -> Option<Self> {
        let (number, version) = path
            .file_name()?
            .to_str()?
            .strip_suffix(".zip")?
            .split_once('_')?;
        Some(Self {
            number: number.parse().ok()?,
            version: version.parse().ok()?,
            bytes: fs::metadata(&path).ok()?.len(),
            path,
        })
    }
}

struct Limits {
    bytes: u64,
    files: usize,
}

impl Backups {
    /// Uses this directory for the backups of one server. No other server can use the same directory.
    #[must_use]
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Lists the backups. The newest one is the first.
    ///
    /// # Errors
    ///
    /// The software cannot read the directory.
    pub fn list(&self) -> Result<Vec<Backup>, BackupError> {
        let entries = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result.map_err(|error| self.failed(error))?,
        };
        let mut backups = Vec::new();
        for entry in entries {
            let path = entry.map_err(|error| self.failed(error))?.path();
            backups.extend(Backup::from_path(path));
        }
        backups.sort_by_key(|backup| std::cmp::Reverse(backup.number));
        Ok(backups)
    }

    /// Copies the worlds of a server into a new backup. Then it deletes the oldest backups, and keeps [`MAX_BACKUPS`].
    ///
    /// `version` is the version of the installed server. The server must not operate.
    /// The result is `None` if the server has no world at this time.
    /// `on_progress` gets the number of copied bytes.
    ///
    /// # Errors
    ///
    /// The software cannot copy the full world. The old backups then do not change. Do not update the server.
    pub fn create(
        &self,
        directory: &ServerDirectory,
        game: &GameDefinition,
        version: &Version,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<Option<Backup>, BackupError> {
        self.create_with(directory, game, version, on_progress, &LIMITS)
    }

    fn create_with(
        &self,
        directory: &ServerDirectory,
        game: &GameDefinition,
        version: &Version,
        on_progress: &mut dyn FnMut(u64),
        limits: &Limits,
    ) -> Result<Option<Backup>, BackupError> {
        private::create_directory(&self.directory).map_err(|error| self.failed(error))?;
        self.remove_temporary_files()
            .map_err(|error| self.failed(error))?;
        let temporary = tempfile::Builder::new()
            .prefix(TEMPORARY)
            .tempfile_in(&self.directory)
            .map_err(|error| self.failed(error))?;
        let archive = Archive {
            writer: ZipWriter::new(temporary.as_file()),
            bytes: 0,
            files: 0,
            limits,
            on_progress,
        };
        if archive.write(directory, &game.backup)? == 0 {
            return Ok(None);
        }
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| self.failed(error))?;

        let old = self.list()?;
        // The clock of the computer can change. The new backup must have the highest number.
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |time| u64::try_from(time.as_millis()).unwrap_or(0));
        let number = old
            .first()
            .map_or(now, |newest| now.max(newest.number.saturating_add(1)));
        let path = self.directory.join(format!("{number}_{version}.zip"));
        temporary
            .persist_noclobber(&path)
            .map_err(|error| self.failed(error.error))?;
        for backup in old.iter().skip(MAX_BACKUPS - 1) {
            fs::remove_file(&backup.path).map_err(|error| failed(&backup.path, error))?;
        }
        Ok(Backup::from_path(path))
    }

    /// Replaces the worlds of a server with the worlds of a backup. The server must not operate.
    ///
    /// The software does not delete the present worlds. It moves them into a new directory in the server directory,
    /// and the result is the name of this directory. The result is `None` if the server had no world.
    ///
    /// # Errors
    ///
    /// The backup is not correct, or the software cannot write the worlds.
    pub fn restore(
        &self,
        backup: &Backup,
        directory: &ServerDirectory,
        game: &GameDefinition,
        version: &Version,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<Option<PathBuf>, BackupError> {
        if backup.version > *version {
            return Err(BackupError::NewerWorld {
                backup: backup.version.clone(),
                server: version.clone(),
            });
        }
        let staging = extract(backup, directory, game, on_progress)?;
        let failed = |replaced: Option<&PathBuf>| {
            let replaced = replaced.cloned();
            move |source| BackupError::Restore { replaced, source }
        };
        let mut replaced = None;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let name = format!("world-before-{}", now.map_or(0, |time| time.as_millis()));
        for world in &game.backup {
            let world = Path::new(world.as_str());
            let old = Path::new(&name).join(world);
            if let Some(parent) = old.parent() {
                directory
                    .create_directory(parent)
                    .map_err(failed(replaced.as_ref()))?;
            }
            if present(directory.rename(world, &old)).map_err(failed(replaced.as_ref()))? {
                replaced = Some(PathBuf::from(&name));
            }
            present(staging.put(world)).map_err(failed(replaced.as_ref()))?;
        }
        if replaced.is_none() {
            // The directory is empty.
            let _ = directory.remove(Path::new(&name));
        }
        Ok(replaced)
    }

    /// Deletes the incomplete backups that a power failure can leave.
    fn remove_temporary_files(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(TEMPORARY) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    fn failed(&self, source: io::Error) -> BackupError {
        failed(&self.directory, source)
    }
}

fn failed(path: &Path, source: io::Error) -> BackupError {
    BackupError::Backup {
        path: path.to_owned(),
        source,
    }
}

/// Tells if the operation found its file or directory.
fn present(result: io::Result<()>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// A new backup.
struct Archive<'a> {
    writer: ZipWriter<&'a File>,
    bytes: u64,
    files: usize,
    limits: &'a Limits,
    on_progress: &'a mut dyn FnMut(u64),
}

impl Archive<'_> {
    /// Writes the full archive. The result is the number of files in it.
    fn write(
        mut self,
        directory: &ServerDirectory,
        worlds: &[RelativePath],
    ) -> Result<usize, BackupError> {
        for path in worlds {
            self.add(directory, path).map_err(BackupError::World)?;
        }
        let end = self.writer.finish();
        end.map_err(|error| BackupError::World(error.into()))?;
        Ok(self.files)
    }

    /// Adds a file, or a directory with all its files. It is not an error if nothing is there.
    fn add(&mut self, directory: &ServerDirectory, path: &RelativePath) -> io::Result<()> {
        let path = Path::new(path.as_str());
        let files = self.files;
        let result = directory.visit(path, &mut |path, file| self.add_file(path, file));
        match result {
            Err(error) if error.kind() == io::ErrorKind::NotFound && self.files == files => Ok(()),
            result => result,
        }
    }

    fn add_file(&mut self, path: &Path, file: File) -> io::Result<()> {
        let too_large = || {
            Err(io::Error::other(
                "the world is larger than the software permits",
            ))
        };
        self.files += 1;
        let remaining = self.limits.bytes - self.bytes;
        if self.files > self.limits.files || file.metadata()?.len() > remaining {
            return too_large();
        }
        let parts: Option<Vec<_>> = path.iter().map(|part| part.to_str()).collect();
        let name = parts.map(|parts| parts.join("/")).ok_or_else(|| {
            io::Error::other(format!(
                "the name of the file `{}` contains characters that are not permitted",
                path.display()
            ))
        })?;
        // The fastest level. The files of the two games are already compressed, or they are small.
        let options = SimpleFileOptions::default()
            .large_file(true)
            .compression_level(Some(1));
        self.writer.start_file(name, options)?;
        let mut file = file.take(remaining + 1);
        let mut buffer = vec![0; 1024 * 1024];
        loop {
            let size = match file.read(&mut buffer)? {
                0 => return Ok(()),
                size => size,
            };
            io::Write::write_all(&mut self.writer, &buffer[..size])?;
            self.bytes += size as u64;
            if self.bytes > self.limits.bytes {
                return too_large();
            }
            (self.on_progress)(self.bytes);
        }
    }
}

/// Writes the files of a backup into a new directory in the server directory. The present world does not change.
fn extract<'a>(
    backup: &Backup,
    directory: &'a ServerDirectory,
    game: &GameDefinition,
    on_progress: &mut dyn FnMut(u64),
) -> Result<Staging<'a>, BackupError> {
    let damaged = |error: &dyn std::fmt::Display| BackupError::Damaged {
        path: backup.path.clone(),
        cause: error.to_string(),
    };
    let restore = |source| BackupError::Restore {
        replaced: None,
        source,
    };
    let file = File::open(&backup.path).map_err(|error| failed(&backup.path, error))?;
    let mut archive = ZipArchive::new(file).map_err(|error| damaged(&error))?;
    let staging = Staging::new(directory).map_err(restore)?;
    let mut bytes = 0;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|error| damaged(&error))?;
        let path = file
            .name()
            .ok()
            .and_then(|name| world_path(&name, game))
            .ok_or_else(|| damaged(&"it contains a file that is not a part of the world"))?;
        // An error of the backup is not an error of the server directory.
        let mut problem = None;
        let mut reader = Source {
            file: &mut file,
            problem: &mut problem,
        };
        let result = staging.write(&path, &mut reader);
        if let Some(problem) = problem {
            return Err(damaged(&problem));
        }
        result.map_err(restore)?;
        bytes += file.size();
        on_progress(bytes);
    }
    Ok(staging)
}

/// Keeps the error of the backup file.
struct Source<'a, R> {
    file: R,
    problem: &'a mut Option<String>,
}

impl<R: Read> Read for Source<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer).inspect_err(|error| {
            *self.problem = Some(error.to_string());
        })
    }
}

/// The path of a file of the world. `None` if the name can leave the location of the world.
fn world_path(name: &str, game: &GameDefinition) -> Option<PathBuf> {
    let is_part = |part: &str| !matches!(part, "" | "." | "..") && !part.contains(['\\', '\0']);
    let in_world = |world: &RelativePath| {
        name.strip_prefix(world.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    (name.split('/').all(is_part) && game.backup.iter().any(in_world)).then(|| name.into())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::TempDir;

    use super::*;
    use crate::{definitions, staging};

    struct Test {
        server: TempDir,
        /// The software deletes the backups at the end of the test.
        _root: TempDir,
        backups: Backups,
        game: GameDefinition,
        version: Version,
    }

    impl Test {
        /// A Minecraft server with a small world.
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let test = Self {
                server: tempfile::tempdir().unwrap(),
                backups: Backups::new(root.path().join("backups")),
                _root: root,
                game: definitions().unwrap().swap_remove(0),
                version: "1.21.11".parse().unwrap(),
            };
            test.write("server.jar", "server");
            test.write("world/level.dat", "first");
            test.write("world/region/r.0.0.mca", &"a".repeat(3_000_000));
            test
        }

        fn directory(&self) -> ServerDirectory {
            ServerDirectory::open(self.server.path()).unwrap()
        }

        fn create(&self) -> Result<Option<Backup>, BackupError> {
            self.create_with(&LIMITS)
        }

        fn create_with(&self, limits: &Limits) -> Result<Option<Backup>, BackupError> {
            let mut progress = Vec::new();
            let result = self.backups.create_with(
                &self.directory(),
                &self.game,
                &self.version,
                &mut |bytes| progress.push(bytes),
                limits,
            );
            assert!(progress.is_sorted());
            // No incomplete backup stays.
            for name in names(&self.backups.directory) {
                assert!(!name.starts_with(TEMPORARY), "{name}");
            }
            result
        }

        fn restore(&self, backup: &Backup) -> Result<Option<PathBuf>, BackupError> {
            let directory = self.directory();
            let result =
                self.backups
                    .restore(backup, &directory, &self.game, &self.version, &mut |_| ());
            assert!(!self.server.path().join(staging::NAME).exists());
            result
        }

        fn write(&self, path: &str, contents: &str) {
            let path = self.server.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn read(&self, path: impl AsRef<Path>) -> String {
            fs::read_to_string(self.server.path().join(path)).unwrap()
        }

        /// Makes a backup file with different contents.
        fn backup_with(&self, names: &[&str]) -> Backup {
            private::create_directory(&self.backups.directory).unwrap();
            let path = self.backups.directory.join("1_1.21.11.zip");
            let mut archive = ZipWriter::new(File::create(&path).unwrap());
            for name in names {
                let options = SimpleFileOptions::default();
                archive.start_file(*name, options).unwrap();
                archive.write_all(b"changed").unwrap();
            }
            archive.finish().unwrap();
            Backup::from_path(path).unwrap()
        }
    }

    fn names(directory: &Path) -> Vec<String> {
        let entries = fs::read_dir(directory).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    #[test]
    fn restores_the_world() {
        let test = Test::new();
        let backup = test.create().unwrap().unwrap();
        assert_eq!(backup.version(), &test.version);
        assert!(backup.bytes() > 0 && backup.bytes() < 3_000_000);
        assert!(backup.time().elapsed().unwrap() < Duration::from_mins(5));
        assert_eq!(test.backups.list().unwrap(), slice(&backup));

        test.write("world/level.dat", "second");
        test.write("world/new.dat", "new");
        let old = test.restore(&backup).unwrap().unwrap();
        assert_eq!(test.read("world/level.dat"), "first");
        assert_eq!(test.read("world/region/r.0.0.mca").len(), 3_000_000);
        assert!(!test.server.path().join("world/new.dat").exists());
        assert_eq!(test.read("server.jar"), "server");
        // The user can change their mind.
        assert_eq!(test.read(old.join("world/level.dat")), "second");
        assert_eq!(test.read(old.join("world/new.dat")), "new");
    }

    fn slice(backup: &Backup) -> &[Backup] {
        std::slice::from_ref(backup)
    }

    #[test]
    fn restores_the_world_into_a_new_server() {
        let test = Test::new();
        let backup = test.create().unwrap().unwrap();
        fs::remove_dir_all(test.server.path().join("world")).unwrap();
        assert_eq!(test.restore(&backup).unwrap(), None);
        assert_eq!(names(test.server.path()), ["server.jar", "world"]);
        assert_eq!(test.read("world/level.dat"), "first");
    }

    #[test]
    fn a_server_without_a_world_has_no_backup() {
        let test = Test::new();
        assert_eq!(test.backups.list().unwrap(), []);
        fs::remove_dir_all(test.server.path().join("world")).unwrap();
        assert_eq!(test.create().unwrap(), None);
        fs::create_dir(test.server.path().join("world")).unwrap();
        assert_eq!(test.create().unwrap(), None);
        assert_eq!(names(&test.backups.directory), [""; 0]);
    }

    #[test]
    fn keeps_only_the_newest_backups() {
        let test = Test::new();
        private::create_directory(&test.backups.directory).unwrap();
        // The clock of the computer was incorrect. The software also ignores the files of the user.
        let future = 1 << 50;
        for name in [&format!("{future}_1.21.1.zip"), "my world.zip", "1_a.zip"] {
            fs::write(test.backups.directory.join(name), "").unwrap();
        }
        // A power failure stopped an earlier backup.
        let incomplete = format!("{TEMPORARY}abc");
        fs::write(test.backups.directory.join(incomplete), "").unwrap();
        for number in 1..=7 {
            let backup = test.create().unwrap().unwrap();
            assert_eq!(backup.number, future + number);
            assert_eq!(test.backups.list().unwrap()[0], backup);
        }
        let numbers = test.backups.list().unwrap().into_iter();
        let numbers: Vec<_> = numbers.map(|backup| backup.number - future).collect();
        assert_eq!(numbers, [7, 6, 5, 4, 3]);
        assert_eq!(names(&test.backups.directory).len(), MAX_BACKUPS + 2);
    }

    #[test]
    fn an_older_server_does_not_get_a_newer_world() {
        let mut test = Test::new();
        let backup = test.create().unwrap().unwrap();
        test.version = "1.21.10".parse().unwrap();
        let error = test.restore(&backup).unwrap_err();
        assert!(matches!(error, BackupError::NewerWorld { .. }), "{error}");
        test.version = "26.4.1".parse().unwrap();
        assert!(test.restore(&backup).is_ok());
    }

    #[test]
    fn a_world_that_is_too_large_does_not_delete_a_backup() {
        let test = Test::new();
        let first = test.create().unwrap().unwrap();
        for (bytes, files) in [(3_000_004, 2), (3_000_005, 1), (0, 2)] {
            let error = test.create_with(&Limits { bytes, files }).unwrap_err();
            assert!(matches!(error, BackupError::World(_)), "{error}");
        }
        assert_eq!(test.backups.list().unwrap(), slice(&first));
        let limits = Limits {
            bytes: 3_000_005,
            files: 2,
        };
        assert!(test.create_with(&limits).unwrap().is_some());
    }

    #[test]
    fn a_damaged_backup_changes_nothing() {
        let test = Test::new();
        let backup = test.create().unwrap().unwrap();
        let correct = fs::read(backup.path()).unwrap();
        // The contents of a file start after its name and its additional data. The header gives the length of this data.
        let name = b"world/level.dat";
        let start = correct.windows(name.len()).position(|bytes| bytes == name);
        let start = start.unwrap();
        let additional = usize::from(correct[start - 2]);
        let mut changed = correct.clone();
        changed[start + name.len() + additional + 2] ^= 1;
        for damaged in [&correct[..correct.len() / 2], b"", &changed] {
            fs::write(backup.path(), damaged).unwrap();
            let error = test.restore(&backup).unwrap_err();
            assert!(matches!(error, BackupError::Damaged { .. }), "{error}");
            assert_eq!(names(test.server.path()), ["server.jar", "world"]);
            assert_eq!(test.read("world/level.dat"), "first");
        }
        fs::remove_file(backup.path()).unwrap();
        let error = test.restore(&backup).unwrap_err();
        assert!(matches!(error, BackupError::Backup { .. }), "{error}");
    }

    #[test]
    fn a_backup_contains_only_the_world() {
        let test = Test::new();
        for name in [
            "server.jar",
            "worlds/a",
            "../a",
            "/world/a",
            "world/../server.jar",
            "world/../../a",
            "world//a",
            "world/./a",
            "world/a\\b",
            "world\\a",
            "C:/world/a",
            "world/",
        ] {
            let backup = test.backup_with(&["world/level.dat", name]);
            let error = test.restore(&backup).unwrap_err();
            assert!(matches!(error, BackupError::Damaged { .. }), "{name}");
            assert_eq!(names(test.server.path()), ["server.jar", "world"], "{name}");
            assert_eq!(test.read("server.jar"), "server");
            assert_eq!(test.read("world/level.dat"), "first");
        }
        let backup = test.backup_with(&["world/level.dat"]);
        test.restore(&backup).unwrap();
        assert_eq!(test.read("world/level.dat"), "changed");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_world_does_not_show_or_change_other_files() {
        use std::os::unix::fs::symlink;

        let test = Test::new();
        let backup = test.create().unwrap().unwrap();
        let user = tempfile::tempdir().unwrap();
        let user = user.path();
        fs::write(user.join("level.dat"), "private").unwrap();

        // A hacked game server wants a copy of a file of the user.
        let world = test.server.path().join("world");
        symlink(user.join("level.dat"), world.join("link")).unwrap();
        assert!(matches!(test.create(), Err(BackupError::World(_))));
        fs::remove_dir_all(&world).unwrap();
        symlink(user, &world).unwrap();
        assert!(matches!(test.create(), Err(BackupError::World(_))));
        assert_eq!(test.backups.list().unwrap(), slice(&backup));

        // The restoration operates also in this condition, and it does not follow the link.
        symlink(user, test.server.path().join(staging::NAME)).unwrap();
        let old = test.restore(&backup).unwrap().unwrap();
        assert_eq!(test.read("world/level.dat"), "first");
        assert!(!world.is_symlink());
        assert!(test.server.path().join(old).join("world").is_symlink());
        assert_eq!(names(user), ["level.dat"]);
        assert_eq!(
            fs::read_to_string(user.join("level.dat")).unwrap(),
            "private"
        );
    }
}
