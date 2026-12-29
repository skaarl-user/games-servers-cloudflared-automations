//! Virtual drives: a letter that shows a directory as the root of a drive.
//!
//! The command `subst` makes the same drives. A letter exists only for the programs of this user.
//! It gives no rights: Windows examines the rights of the directory as before.

use std::{
    ffi::OsString,
    io,
    path::{Component, Path, PathBuf, Prefix, absolute},
};

use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    Storage::FileSystem::{
        DDD_EXACT_MATCH_ON_REMOVE, DDD_NO_BROADCAST_SYSTEM, DDD_RAW_TARGET_PATH,
        DDD_REMOVE_DEFINITION, DEFINE_DOS_DEVICE_FLAGS, DefineDosDeviceW, QueryDosDeviceW,
    },
};

use super::{successful, wide};

/// The order in which the software looks for a free letter.
///
/// Windows gives new disks the first free letter, and network directories the last free letter. Thus, start between them.
const LETTERS: &str = "RQPONMLKJIHGSTUVWXYZ";
/// The maximum length of a path in Windows.
const MAX_CHARACTERS: usize = 32_768;

/// A virtual drive. It stays until [`VirtualDrive::remove`], or until the user signs out.
///
/// Thus, a game server can continue to save the world when the daemon stops.
#[derive(Debug, Clone)]
pub(crate) struct VirtualDrive {
    letter: char,
    /// The internal name of the directory, with a zero at the end.
    target: Vec<u16>,
}

impl VirtualDrive {
    /// Makes a drive for a directory. If an earlier daemon made it and stopped, the result is the same drive.
    pub(crate) fn new(directory: &Path) -> io::Result<Self> {
        let target = target(directory)?;
        let mut free = None;
        for letter in LETTERS.chars() {
            match target_of(letter)? {
                Some(other) if other == target => return Ok(Self { letter, target }),
                Some(_) => {}
                None => free = free.or(Some(letter)),
            }
        }
        let letter =
            free.ok_or_else(|| io::Error::other("this computer has no free drive letter"))?;
        define(letter, &target, 0)?;
        // A different program can use the same letter at the same time.
        if target_of(letter)?.as_ref() != Some(&target) {
            return Err(io::Error::other("a different program changed the drive"));
        }
        Ok(Self { letter, target })
    }

    /// The directory as the root of the drive, for example `R:\`.
    pub(crate) fn root(&self) -> PathBuf {
        PathBuf::from(format!(r"{}:\", self.letter))
    }

    /// Removes the letter. The directory does not change.
    pub(crate) fn remove(&self) -> io::Result<()> {
        let removed = define(
            self.letter,
            &self.target,
            DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE,
        );
        // The user can also remove the letter.
        if removed.is_err() && target_of(self.letter)?.as_ref() != Some(&self.target) {
            return Ok(());
        }
        removed
    }
}

/// The internal name of a directory. It has no `\` at its end.
fn target(directory: &Path) -> io::Result<Vec<u16>> {
    let directory: PathBuf = absolute(directory)?.components().collect();
    let on_a_drive = matches!(
        directory.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_))
    );
    if !on_a_drive {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the directory is not on a drive of this computer",
        ));
    }
    let mut target = OsString::from(r"\??\");
    target.push(directory);
    wide(target)
}

fn name(letter: char) -> io::Result<Vec<u16>> {
    wide(format!("{letter}:"))
}

/// Adds or removes a letter. The desktop does not get a message, because a program that does not answer could stop us.
fn define(letter: char, target: &[u16], change: DEFINE_DOS_DEVICE_FLAGS) -> io::Result<()> {
    let name = name(letter)?;
    let flags = DDD_RAW_TARGET_PATH | DDD_NO_BROADCAST_SYSTEM | change;
    // SAFETY: the two texts end with zero, and they exist during the call.
    successful(unsafe { DefineDosDeviceW(flags, name.as_ptr(), target.as_ptr()) })
}

/// The internal name that a letter shows now, with a zero at the end.
pub(crate) fn target_of(letter: char) -> io::Result<Option<Vec<u16>>> {
    let name = name(letter)?;
    let mut buffer = vec![0; MAX_CHARACTERS];
    let size = u32::try_from(buffer.len()).map_err(io::Error::other)?;
    // SAFETY: `name` ends with zero, and `buffer` has space for `size` characters.
    if unsafe { QueryDosDeviceW(name.as_ptr(), buffer.as_mut_ptr(), size) } == 0 {
        let error = io::Error::last_os_error();
        let is_free = error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.cast_signed());
        return if is_free { Ok(None) } else { Err(error) };
    }
    // Each name ends with zero. The first name is the present one, and the others are older.
    let length = buffer.iter().position(|character| *character == 0);
    buffer.truncate(length.map_or(buffer.len(), |length| length + 1));
    Ok(Some(buffer))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_drive_shows_only_its_directory() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.txt"), "a").unwrap();
        let drive = VirtualDrive::new(root.path()).unwrap();
        assert_eq!(fs::read(drive.root().join("a.txt")).unwrap(), b"a");
        assert_eq!(fs::read(drive.root().join(r"..\a.txt")).unwrap(), b"a");
        fs::write(drive.root().join("b.txt"), "b").unwrap();
        assert_eq!(fs::read(root.path().join("b.txt")).unwrap(), b"b");

        // The next start of the same server gets the same letter.
        let again = VirtualDrive::new(&root.path().join("")).unwrap();
        assert_eq!(again.root(), drive.root());
        // A different server gets a different letter.
        let other = tempfile::tempdir().unwrap();
        let other = VirtualDrive::new(other.path()).unwrap();
        assert_ne!(other.root(), drive.root());

        drive.remove().unwrap();
        assert!(!drive.root().exists());
        assert!(other.root().exists());
        assert!(root.path().join("a.txt").exists());
        other.remove().unwrap();
        // The letter does not exist now, and this is not an error.
        other.remove().unwrap();
    }

    #[test]
    fn rejects_a_directory_that_is_not_on_a_drive() {
        for path in [r"\\server\share\a", r"\\?\C:\a", r"\\.\pipe\a"] {
            assert!(VirtualDrive::new(Path::new(path)).is_err(), "{path}");
        }
    }
}
