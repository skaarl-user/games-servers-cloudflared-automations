//! The files of a game server. The software handles them as hostile data (ADR 0011).
//!
//! A hacked game server controls all files in its directory. It can replace a file with a link to a file of the user.
//! The functions of this module never follow a link. Use them for each access to this directory.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

use crate::unique;

/// The maximum number of directories in directories. A game server does not need more.
const MAX_DEPTH: usize = 64;

/// The directory of one game server.
#[derive(Debug)]
pub struct ServerDirectory {
    root: platform::Directory,
}

impl ServerDirectory {
    /// Opens the directory of a game server.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system. The directory itself must not be a link.
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            root: platform::Directory::open(path)?,
        })
    }

    /// Reads a file with a maximum size.
    ///
    /// # Errors
    ///
    /// Returns an error if a part of the path is a link, or if the file is too large.
    pub fn read(&self, path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
        let (parent, name) = self.parent(path)?;
        let mut contents = Vec::new();
        let file = parent.file(name).map_err(|error| in_path(path, &error))?;
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut contents)?;
        if contents.len() as u64 > max_bytes {
            return Err(refused(path, "the file is too large"));
        }
        Ok(contents)
    }

    /// Writes a file. It replaces a file or a link with this name, and it does not change the target of the link.
    ///
    /// # Errors
    ///
    /// Returns an error if a directory in the path does not exist or is a link.
    pub fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        let (parent, name) = self.parent(path)?;
        let temporary = PathBuf::from(format!("{}.tmp", unique::name()));
        let result = parent.new_file(&temporary).and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()?;
            drop(file);
            parent.rename(&temporary, name)
        });
        if result.is_err() {
            // The first error is more important than a temporary file that stays.
            let _ = parent.remove(&temporary);
        }
        result.map_err(|error| in_path(path, &error))
    }

    /// Gives each file in `path` and in its subdirectories to `visit`, for example to make a backup.
    ///
    /// The paths are relative to the directory of the game server. An empty `path` is this directory.
    ///
    /// # Errors
    ///
    /// Stops at the first link, device, or pipe, and at the first error of `visit`.
    pub fn visit(
        &self,
        path: &Path,
        visit: &mut dyn FnMut(&Path, File) -> io::Result<()>,
    ) -> io::Result<()> {
        let directory = if path.as_os_str().is_empty() {
            self.root.try_clone()?
        } else {
            let (parent, name) = self.parent(path)?;
            parent
                .directory(name)
                .map_err(|error| in_path(path, &error))?
        };
        visit_directory(&directory, path, MAX_DEPTH, visit)
    }

    /// Opens the parent directory of a path. The result also contains the last part of the path.
    fn parent<'a>(&self, path: &'a Path) -> io::Result<(platform::Directory, &'a Path)> {
        let mut parts = path.components().map(|part| match part {
            Component::Normal(name) => Ok(Path::new(name)),
            _ => Err(refused(path, "the path leaves the directory")),
        });
        let mut directory = self.root.try_clone()?;
        let mut name = parts
            .next()
            .ok_or_else(|| refused(path, "the path is empty"))??;
        for next in parts {
            directory = directory
                .directory(name)
                .map_err(|error| in_path(path, &error))?;
            name = next?;
        }
        Ok((directory, name))
    }
}

fn visit_directory(
    directory: &platform::Directory,
    path: &Path,
    depth: usize,
    visit: &mut dyn FnMut(&Path, File) -> io::Result<()>,
) -> io::Result<()> {
    let Some(depth) = depth.checked_sub(1) else {
        return Err(refused(path, "there are too many subdirectories"));
    };
    for name in directory.names()? {
        let path = path.join(&name);
        match directory
            .entry(&name)
            .map_err(|error| in_path(&path, &error))?
        {
            platform::Entry::Directory(directory) => {
                visit_directory(&directory, &path, depth, visit)?;
            }
            platform::Entry::File(file) => visit(&path, file)?,
        }
    }
    Ok(())
}

const LINK: &str =
    "it is a link, a device, or a pipe. A hacked game server can make such an object";

fn refused(path: &Path, cause: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the software refuses {}: {cause}", path.display()),
    )
}

fn in_path(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(target_os = "linux")]
mod platform {
    use std::{
        ffi::OsStr,
        fs::File,
        io,
        os::{fd::OwnedFd, unix::ffi::OsStrExt},
        path::{Path, PathBuf},
    };

    use rustix::{
        fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, fstat, openat, renameat, unlinkat},
        io::Errno,
    };

    use super::LINK;

    #[derive(Debug)]
    pub(super) struct Directory(OwnedFd);

    #[derive(Debug)]
    pub(super) enum Entry {
        Directory(Directory),
        File(File),
    }

    /// `NONBLOCK`: without this option, a named pipe stops the software.
    const READ: OFlags = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);

    impl Directory {
        pub(super) fn open(path: &Path) -> io::Result<Self> {
            open_directory(CWD, path)
        }

        pub(super) fn try_clone(&self) -> io::Result<Self> {
            self.0.try_clone().map(Self)
        }

        /// Opens a subdirectory. `name` is one part of a path, so the result is always in this directory.
        pub(super) fn directory(&self, name: &Path) -> io::Result<Self> {
            open_directory(&self.0, name)
        }

        pub(super) fn file(&self, name: &Path) -> io::Result<File> {
            match self.entry(name)? {
                Entry::File(file) => Ok(file),
                Entry::Directory(_) => Err(io::ErrorKind::IsADirectory.into()),
            }
        }

        pub(super) fn entry(&self, name: &Path) -> io::Result<Entry> {
            let object = openat(&self.0, name, READ, Mode::empty()).map_err(link)?;
            let information = fstat(&object)?;
            match FileType::from_raw_mode(information.st_mode) {
                FileType::Directory => Ok(Entry::Directory(Self(object))),
                // A second name of the file can be outside this directory.
                FileType::RegularFile if information.st_nlink == 1 => {
                    Ok(Entry::File(object.into()))
                }
                _ => Err(io::Error::new(io::ErrorKind::InvalidData, LINK)),
            }
        }

        pub(super) fn names(&self) -> io::Result<Vec<PathBuf>> {
            let mut names = Vec::new();
            for entry in Dir::read_from(&self.0)? {
                let entry = entry?;
                let name = entry.file_name().to_bytes();
                if name != b"." && name != b".." {
                    names.push(OsStr::from_bytes(name).into());
                }
            }
            Ok(names)
        }

        pub(super) fn new_file(&self, name: &Path) -> io::Result<File> {
            let options = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
            let mode = Mode::RUSR | Mode::WUSR;
            Ok(openat(&self.0, name, options, mode)?.into())
        }

        pub(super) fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            Ok(renameat(&self.0, from, &self.0, to)?)
        }

        pub(super) fn remove(&self, name: &Path) -> io::Result<()> {
            Ok(unlinkat(&self.0, name, AtFlags::empty())?)
        }
    }

    fn open_directory(parent: impl std::os::fd::AsFd, name: &Path) -> io::Result<Directory> {
        openat(parent, name, READ | OFlags::DIRECTORY, Mode::empty())
            .map(Directory)
            .map_err(link)
    }

    /// Linux reports a link with `LOOP`, or with `NOTDIR` when the software expects a directory.
    fn link(error: Errno) -> io::Error {
        match error {
            Errno::LOOP | Errno::NOTDIR | Errno::NXIO => {
                io::Error::new(io::ErrorKind::InvalidData, LINK)
            }
            error => error.into(),
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{
        fs::{self, File},
        io,
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::{Path, PathBuf},
    };

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    use super::LINK;

    /// An open directory. While it is open, no other program can rename or delete it, or its parents.
    /// Thus, a path that starts with this directory cannot change to a link.
    #[derive(Debug)]
    pub(super) struct Directory {
        path: PathBuf,
        open: Vec<File>,
    }

    #[derive(Debug)]
    pub(super) enum Entry {
        Directory(Directory),
        File(File),
    }

    impl Directory {
        pub(super) fn open(path: &Path) -> io::Result<Self> {
            Self::new(path.to_owned(), &[])
        }

        fn new(path: PathBuf, parents: &[File]) -> io::Result<Self> {
            let object = open(&path)?;
            if !object.metadata()?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            Self::from_open(path, parents, object)
        }

        fn from_open(path: PathBuf, parents: &[File], object: File) -> io::Result<Self> {
            let mut open = clone_all(parents)?;
            open.push(object);
            Ok(Self { path, open })
        }

        pub(super) fn try_clone(&self) -> io::Result<Self> {
            Ok(Self {
                path: self.path.clone(),
                open: clone_all(&self.open)?,
            })
        }

        pub(super) fn directory(&self, name: &Path) -> io::Result<Self> {
            Self::new(self.path.join(name), &self.open)
        }

        pub(super) fn file(&self, name: &Path) -> io::Result<File> {
            match self.entry(name)? {
                Entry::File(file) => Ok(file),
                Entry::Directory(_) => Err(io::ErrorKind::IsADirectory.into()),
            }
        }

        pub(super) fn entry(&self, name: &Path) -> io::Result<Entry> {
            let path = self.path.join(name);
            let object = open(&path)?;
            if object.metadata()?.is_dir() {
                Self::from_open(path, &self.open, object).map(Entry::Directory)
            // A second name of the file can be outside this directory.
            } else if crate::system::number_of_names(&object)? == 1 {
                Ok(Entry::File(object))
            } else {
                Err(io::Error::new(io::ErrorKind::InvalidData, LINK))
            }
        }

        pub(super) fn names(&self) -> io::Result<Vec<PathBuf>> {
            fs::read_dir(&self.path)?
                .map(|entry| Ok(entry?.file_name().into()))
                .collect()
        }

        pub(super) fn new_file(&self, name: &Path) -> io::Result<File> {
            File::create_new(self.path.join(name))
        }

        pub(super) fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            fs::rename(self.path.join(from), self.path.join(to))
        }

        pub(super) fn remove(&self, name: &Path) -> io::Result<()> {
            fs::remove_file(self.path.join(name))
        }
    }

    fn clone_all(files: &[File]) -> io::Result<Vec<File>> {
        files.iter().map(File::try_clone).collect()
    }

    /// Opens a file or a directory. If it is a link, Windows opens the link and not its target.
    fn open(path: &Path) -> io::Result<File> {
        let object = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        if object.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            Ok(object)
        } else {
            Err(io::Error::new(io::ErrorKind::InvalidData, LINK))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs};

    use super::*;

    /// A directory of a game server, and a file of the user outside it.
    struct Test {
        root: tempfile::TempDir,
    }

    impl Test {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            fs::create_dir_all(root.path().join("server/world/region")).unwrap();
            fs::create_dir(root.path().join("user")).unwrap();
            fs::write(root.path().join("user/secret.txt"), "private").unwrap();
            fs::write(root.path().join("server/world/level.dat"), "level").unwrap();
            fs::write(root.path().join("server/world/region/r.0.0"), "region").unwrap();
            Self { root }
        }

        fn server(&self) -> PathBuf {
            self.root.path().join("server")
        }

        fn secret(&self) -> PathBuf {
            self.root.path().join("user/secret.txt")
        }

        fn open(&self) -> ServerDirectory {
            ServerDirectory::open(&self.server()).unwrap()
        }

        fn visit(&self) -> io::Result<BTreeMap<PathBuf, String>> {
            let mut found = BTreeMap::new();
            self.open()
                .visit(Path::new("world"), &mut |path, mut file| {
                    let mut text = String::new();
                    file.read_to_string(&mut text)?;
                    found.insert(path.to_owned(), text);
                    Ok(())
                })?;
            Ok(found)
        }
    }

    #[cfg(unix)]
    fn link_file(target: &Path, link: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(unix)]
    fn link_directory(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[cfg(windows)]
    fn link_file(target: &Path, link: &Path) -> io::Result<()> {
        std::os::windows::fs::symlink_file(target, link)
    }

    /// A junction. Each user can make it without administrator rights.
    #[cfg(windows)]
    fn link_directory(target: &Path, link: &Path) {
        // For `cmd.exe`, the text after `/` is an option.
        let paths = [link, target].map(|path| path.to_str().unwrap().replace('/', r"\"));
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .args(paths)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(
            fs::symlink_metadata(link).is_ok(),
            "Windows made no junction"
        );
    }

    #[test]
    fn visits_all_normal_files() {
        let test = Test::new();
        let mut count = 0;
        let mut visit = |_: &Path, _: File| {
            count += 1;
            Ok(())
        };
        test.open().visit(Path::new(""), &mut visit).unwrap();
        assert_eq!(count, 2);
        let found = test.visit().unwrap();
        let expected = [
            (Path::new("world").join("level.dat"), "level".to_owned()),
            (
                Path::new("world").join("region").join("r.0.0"),
                "region".to_owned(),
            ),
        ];
        assert_eq!(found, BTreeMap::from(expected));
    }

    #[test]
    fn reads_and_writes_normal_files() {
        let test = Test::new();
        let directory = test.open();
        let path = Path::new("world/level.dat");
        assert_eq!(directory.read(path, 5).unwrap(), b"level");
        assert!(directory.read(path, 4).is_err());
        directory.write(path, b"new").unwrap();
        directory.write(Path::new("server.conf"), b"a").unwrap();
        assert_eq!(directory.read(path, 5).unwrap(), b"new");
        assert_eq!(fs::read_dir(test.server()).unwrap().count(), 2);
    }

    #[test]
    fn a_path_cannot_leave_the_directory() {
        let test = Test::new();
        let directory = test.open();
        let secret = test.secret();
        for path in [
            Path::new("../user/secret.txt"),
            Path::new("world/../../user/secret.txt"),
            Path::new(""),
            &secret,
        ] {
            assert!(directory.read(path, 100).is_err(), "{}", path.display());
            assert!(directory.write(path, b"x").is_err(), "{}", path.display());
        }
        assert_eq!(fs::read_to_string(secret).unwrap(), "private");
    }

    #[test]
    fn does_not_follow_a_link_to_a_directory() {
        let test = Test::new();
        link_directory(
            &test.root.path().join("user"),
            &test.server().join("world/link"),
        );
        assert!(test.visit().is_err());
        let directory = test.open();
        let path = Path::new("world/link/secret.txt");
        assert!(directory.read(path, 100).is_err());
        assert!(directory.write(path, b"x").is_err());
        assert_eq!(fs::read_to_string(test.secret()).unwrap(), "private");
        assert!(ServerDirectory::open(&test.server().join("world/link")).is_err());
    }

    /// On Windows, this test needs the right to make symbolic links. The build computers of GitHub have it.
    #[test]
    fn does_not_follow_a_link_to_a_file() {
        let test = Test::new();
        let link = link_file(&test.secret(), &test.server().join("world/level.dat.link"));
        // Windows permits such a link only to administrators. A game server never has their rights.
        #[cfg(windows)]
        if let Err(error) = &link
            && error.raw_os_error() == Some(1314)
        {
            eprintln!("This user cannot make the link of this test: {error}");
            return;
        }
        link.unwrap();
        assert!(test.visit().is_err());
        let directory = test.open();
        let path = Path::new("world/level.dat.link");
        assert!(directory.read(path, 100).is_err());
        // The new file replaces the link, and the file of the user does not change.
        directory.write(path, b"x").unwrap();
        assert_eq!(directory.read(path, 100).unwrap(), b"x");
        assert_eq!(fs::read_to_string(test.secret()).unwrap(), "private");
    }

    #[test]
    fn refuses_a_file_with_a_second_name() {
        let test = Test::new();
        fs::hard_link(test.secret(), test.server().join("world/copy")).unwrap();
        assert!(test.visit().is_err());
        let directory = test.open();
        assert!(directory.read(Path::new("world/copy"), 100).is_err());
        directory.write(Path::new("world/copy"), b"x").unwrap();
        assert_eq!(fs::read_to_string(test.secret()).unwrap(), "private");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_named_pipe_without_a_stop() {
        let test = Test::new();
        let pipe = test.server().join("world/pipe");
        let status = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(status.unwrap().success());
        assert!(test.visit().is_err());
    }

    #[test]
    fn stops_at_too_many_subdirectories() {
        let test = Test::new();
        let mut path = test.server().join("world");
        for _ in 0..=MAX_DEPTH {
            path.push("a");
        }
        fs::create_dir_all(path).unwrap();
        assert!(test.visit().is_err());
    }
}
