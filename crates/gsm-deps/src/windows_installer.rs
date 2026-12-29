//! The start of an installer file with Windows Installer.
//!
//! Windows Installer asks the user for administrator rights itself. Our software never has these rights.

use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use gsm_net::Checksum;

use crate::{
    Error, Failure, file_error, joined,
    packages::{Dialog, WindowsPackage},
    process,
};

/// An installer file with a correct checksum. Windows does not let another program change it.
///
/// Reason: Windows Installer reads the file again after the user gave administrator rights.
/// A program without these rights could otherwise replace the file after the check.
#[derive(Debug)]
struct VerifiedFile {
    /// The path without links. A different program can change a link, but it cannot change this path.
    path: PathBuf,
    /// The open file prevents the change.
    _file: File,
}

impl VerifiedFile {
    fn open(path: &Path, checksum: Checksum) -> Result<Self, Error> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;

            // Other programs can read the file. They cannot write, move, or delete it.
            const FILE_SHARE_READ: u32 = 1;
            options.share_mode(FILE_SHARE_READ);
        }
        let mut data = Vec::new();
        let file = options
            .open(path)
            .and_then(|mut file| file.read_to_end(&mut data).map(|_| file))
            .map_err(file_error(path))?;
        checksum.verify(&data)?;
        #[cfg(windows)]
        let path = &gsm_os::final_path(&file).map_err(file_error(path))?;
        Ok(Self {
            path: path.into(),
            _file: file,
        })
    }
}

/// Verifies the installer, starts it, and waits for its end.
pub(crate) async fn install(
    windows: &Path,
    file: &Path,
    checksum: Checksum,
    package: &WindowsPackage,
) -> Result<(), Error> {
    let path = file.to_owned();
    // This work can need one second. It must not stop the other work of the daemon.
    let file = tokio::task::spawn_blocking(move || VerifiedFile::open(&path, checksum));
    let file = joined(file.await)?;
    let program = windows.join("System32").join("msiexec.exe");
    let code = process::install(&program, arguments(&file.path, package)).await?;
    drop(file);
    Ok(result(code)?)
}

fn arguments(file: &Path, package: &WindowsPackage) -> Vec<OsString> {
    let mut arguments = vec!["/i".into(), file.into()];
    arguments.extend(options(package).into_iter().map(OsString::from));
    arguments
}

/// The options for Windows Installer. `winget` also uses them.
pub(crate) fn options(package: &WindowsPackage) -> Vec<&'static str> {
    let dialog = match package.dialog {
        Dialog::Progress => Some("/passive"),
        Dialog::License => None,
    };
    dialog
        .into_iter()
        .chain(["/norestart"])
        .chain(package.property)
        .collect()
}

/// The exit codes are in <https://learn.microsoft.com/en-us/windows/win32/msi/error-codes>.
fn result(code: u32) -> Result<(), Failure> {
    match code {
        // With the last two codes, Windows replaces some files at its next start.
        0 | 1641 | 3010 => Ok(()),
        1602 => Err(Failure::Canceled),
        1618 => Err(Failure::Busy),
        1625 => Err(Failure::Policy),
        code => Err(Failure::Code {
            program: "msiexec",
            code: code.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gsm_core::dependency::Dependency;

    use super::*;
    use crate::packages;

    // The example of NIST for the text "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn a_changed_file_does_not_start() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("installer.msi");
        let checksum = Checksum::sha256(ABC).unwrap();
        let open = || VerifiedFile::open(&path, checksum);
        assert!(matches!(open(), Err(Error::File { .. })));
        fs::write(&path, "abd").unwrap();
        assert!(matches!(open(), Err(Error::Changed(_))));
        fs::write(&path, "abc").unwrap();
        assert!(open().is_ok());
    }

    /// A program without administrator rights must not replace the file while Windows asks the user.
    #[cfg(windows)]
    #[test]
    fn no_program_can_change_the_verified_file() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("directory");
        fs::create_dir(&directory).unwrap();
        let path = directory.join("installer.msi");
        let other = root.path().join("other.msi");
        fs::write(&path, "abc").unwrap();
        fs::write(&other, "changed").unwrap();

        let file = VerifiedFile::open(&path, Checksum::sha256(ABC).unwrap()).unwrap();
        assert!(fs::write(&path, "changed").is_err());
        assert!(File::options().append(true).open(&path).is_err());
        assert!(fs::rename(&other, &path).is_err());
        assert!(fs::rename(&path, root.path().join("moved.msi")).is_err());
        assert!(fs::remove_file(&path).is_err());
        assert!(fs::rename(&directory, root.path().join("moved")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        drop(file);
        fs::write(&path, "changed").unwrap();
    }

    #[test]
    fn the_user_sees_the_license_and_the_progress() {
        let arguments = |dependency| {
            arguments(Path::new("x y.msi"), &packages::windows(dependency))
                .join(" ".as_ref())
                .into_string()
                .unwrap()
        };
        assert_eq!(
            arguments(Dependency::Java { version: 25 }),
            "/i x y.msi /passive /norestart ADDLOCAL=FeatureMain"
        );
        assert_eq!(arguments(Dependency::Xna), "/i x y.msi /norestart");
        for dependency in [Dependency::Cloudflared, Dependency::Tailscale] {
            assert_eq!(arguments(dependency), "/i x y.msi /passive /norestart");
        }
    }

    #[test]
    fn explains_the_exit_codes() {
        for code in [0, 1641, 3010] {
            assert_eq!(result(code), Ok(()));
        }
        assert_eq!(result(1602), Err(Failure::Canceled));
        assert_eq!(result(1618), Err(Failure::Busy));
        assert_eq!(result(1625), Err(Failure::Policy));
        let failure = result(1603).unwrap_err();
        assert_eq!(failure.to_string(), "`msiexec` failed with the code 1603");
    }
}
