//! Files that only the user can read: passwords, tokens, and metadata.
//!
//! A game server cannot reach these files, because they are outside its isolation.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use crate::unique;

/// Makes a directory for private files, or protects it again if it exists.
///
/// All files in this directory get the same protection.
///
/// # Errors
///
/// Returns the error of the operating system.
pub fn create_directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    protect_directory(path)
}

#[cfg(target_os = "linux")]
fn protect_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(windows)]
fn protect_directory(path: &Path) -> io::Result<()> {
    let user = crate::system::Sid::of_user()?.to_string();
    crate::system::rights::replace(path, &crate::formats::private_directory(&user))
}

/// Writes a private file into a directory that [`create_directory`] made.
///
/// A reader sees the full old contents or the full new contents, also after a power failure.
///
/// # Errors
///
/// Returns the error of the operating system. The old file then does not change.
pub fn write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temporary = path.with_added_extension(format!("{}.tmp", unique::name()));
    let result = write_new(&temporary, contents).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        // The first error is more important than a temporary file that stays.
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn write_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_contents() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("a/private");
        create_directory(&directory).unwrap();
        create_directory(&directory).unwrap();
        let file = directory.join("token");
        for contents in ["first", "second"] {
            write(&file, contents.as_bytes()).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), contents);
        }
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    }

    #[test]
    fn a_failure_leaves_no_temporary_file() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("token")).unwrap();
        fs::write(root.path().join("token/file"), "").unwrap();
        assert!(write(&root.path().join("token"), b"x").is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_the_user_has_access() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("private");
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
        create_directory(&directory).unwrap();
        write(&directory.join("token"), b"x").unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&directory), 0o700);
        assert_eq!(mode(&directory.join("token")), 0o600);
    }

    #[cfg(windows)]
    #[test]
    fn only_the_user_and_the_system_have_access() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("private");
        create_directory(&directory).unwrap();
        write(&directory.join("token"), b"x").unwrap();
        let rights = crate::system::rights::read(&directory.join("token")).unwrap();
        // Two entries: the user, and the system. No entry gives access to a different group.
        assert_eq!(rights.matches("(A;").count(), 2, "{rights}");
        assert!(rights.contains(";SY)"), "{rights}");
    }
}
