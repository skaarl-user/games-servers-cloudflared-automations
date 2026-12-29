//! The path of an open file.

use std::{
    ffi::OsString,
    fs::File,
    io,
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    path::{Component, Path, PathBuf, Prefix},
};

use windows_sys::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
};

/// The maximum number of characters. It is the maximum length of a path in Windows.
const MAX_CHARACTERS: usize = 32_768;

/// Gives the path of an open file, for example `C:\directory\file`. This path contains no links.
///
/// If the file is open without permission to delete it, Windows does not rename the file or its directories.
/// Then the path shows this file until you close it. The path that opened the file does not give this certainty,
/// because a different program can change a link in it.
///
/// # Errors
///
/// Returns the error of the operating system, or an error if the file is not on a drive of this computer.
pub fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0_u16; MAX_CHARACTERS];
    let size = u32::try_from(buffer.len()).map_err(io::Error::other)?;
    // SAFETY: `file` is open during the call, and `buffer` has space for `size` characters.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            size,
            FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
        )
    };
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    // If the space is too small, the function writes nothing and gives the necessary size.
    let characters = usize::try_from(length)
        .ok()
        .and_then(|length| buffer.get(..length))
        .ok_or(io::ErrorKind::InvalidFilename)?;
    without_prefix(&PathBuf::from(OsString::from_wide(characters)))
        .ok_or_else(|| io::Error::other("the file is not on a drive of this computer"))
}

/// Changes `\\?\C:\directory` into `C:\directory`, because not all programs accept the first form.
fn without_prefix(path: &Path) -> Option<PathBuf> {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return None;
    };
    let Prefix::VerbatimDisk(letter) = prefix.kind() else {
        return None;
    };
    let mut result = PathBuf::from(format!("{}:", char::from(letter)));
    result.push(components.as_path());
    Some(result)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::windows::fs::OpenOptionsExt, process::Command};

    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    use super::*;

    #[test]
    fn gives_the_path_of_an_open_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a b.msi");
        fs::write(&path, "").unwrap();
        let file = File::open(&path).unwrap();
        let expected = without_prefix(&path.canonicalize().unwrap());
        assert_eq!(Some(final_path(&file).unwrap()), expected);
    }

    /// A local program changes a link after our software opened the file.
    #[test]
    fn a_link_does_not_change_the_path_of_an_open_file() {
        let root = tempfile::tempdir().unwrap();
        let [good, bad, link] = ["good", "bad", "link"].map(|name| root.path().join(name));
        for directory in [&good, &bad] {
            fs::create_dir(directory).unwrap();
            fs::write(
                directory.join("a.msi"),
                directory.as_os_str().as_encoded_bytes(),
            )
            .unwrap();
        }
        // This link needs no administrator rights.
        let make_link = |target: &Path| {
            let mut command = Command::new("cmd");
            command
                .args(["/d", "/c", "mklink", "/J"])
                .args([&link, target]);
            assert!(command.output().unwrap().status.success());
        };
        make_link(&good);
        let file = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(link.join("a.msi"))
            .unwrap();
        fs::remove_dir(&link).unwrap();
        make_link(&bad);

        let path = final_path(&file).unwrap();
        assert_ne!(path, link.join("a.msi"));
        assert_eq!(
            fs::read(&path).unwrap(),
            good.as_os_str().as_encoded_bytes()
        );
        assert!(fs::rename(&good, root.path().join("moved")).is_err());
        assert!(fs::rename(&path, root.path().join("moved.msi")).is_err());
    }

    #[test]
    fn accepts_only_a_file_on_a_drive() {
        assert_eq!(
            without_prefix(Path::new(r"\\?\C:\a b\c.msi")),
            Some(PathBuf::from(r"C:\a b\c.msi"))
        );
        for path in [r"\\?\UNC\server\share\a", r"\\?\Volume{1}\a", r"C:\a", "a"] {
            assert_eq!(without_prefix(Path::new(path)), None, "{path}");
        }
    }
}
