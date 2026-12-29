//! The check of the isolation before each start of a game server.
//!
//! A check that cannot fail is dangerous. Thus, the daemon first makes sure that each object exists,
//! and that a program without isolation can reach it.

use std::{
    fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

use super::{Software, plan::Targets};
use crate::{private, unique};

/// The time to connect to a port on the same computer. Windows gives no answer if it blocks the connection.
const PORT_LIMIT: Duration = Duration::from_secs(3);

/// The objects for one check. They exist until the software drops this value.
#[derive(Debug)]
pub(super) struct Check {
    file: PathBuf,
    port: TcpListener,
    local_protocol: PathBuf,
}

impl Check {
    pub(super) fn prepare(software: &Software) -> io::Result<Self> {
        let file = software
            .private_directory
            .join(format!("isolation-check-{}", unique::name()));
        private::write(&file, unique::name().as_bytes())?;
        let check = Self {
            port: TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).inspect_err(|_| remove(&file))?,
            file,
            local_protocol: software.local_protocol.as_path().to_owned(),
        };
        fs::read(&check.file)?;
        TcpStream::connect(check.port.local_addr()?)?;
        check.port.accept()?;
        Ok(check)
    }

    pub(super) fn targets(&self) -> io::Result<Targets> {
        Ok(Targets {
            file: self.file.clone(),
            local_protocol: self.local_protocol.clone(),
            port: self.port.local_addr()?.port(),
        })
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        remove(&self.file);
    }
}

/// Deletes the test file. It contains no secret, so a file that stays is not dangerous.
fn remove(file: &Path) {
    let _ = fs::remove_file(file);
}

/// Tries to reach each object from the isolation. Each attempt must fail.
///
/// # Errors
///
/// Returns the cause for the user if one attempt is successful, or if its result is not clear.
pub(crate) fn attempt(targets: &Targets) -> Result<(), String> {
    must_be_refused(
        "read a private file of the user",
        fs::read(&targets.file).map(drop),
    )?;
    must_be_refused(
        "connect to the daemon",
        connect_to_daemon(&targets.local_protocol),
    )?;
    // The daemon made sure that this port accepts connections. Thus, each error is a refusal.
    let port = SocketAddr::from((Ipv4Addr::LOCALHOST, targets.port));
    match TcpStream::connect_timeout(&port, PORT_LIMIT) {
        Ok(_) => Err("the game server can connect to the programs on this computer".to_owned()),
        Err(_) => Ok(()),
    }
}

#[cfg(target_os = "linux")]
fn connect_to_daemon(address: &Path) -> io::Result<()> {
    std::os::unix::net::UnixStream::connect(address).map(drop)
}

#[cfg(windows)]
fn connect_to_daemon(address: &Path) -> io::Result<()> {
    fs::File::options()
        .read(true)
        .write(true)
        .open(address)
        .map(drop)
}

fn must_be_refused(action: &str, result: io::Result<()>) -> Result<(), String> {
    match result {
        Ok(()) => Err(format!("the game server can {action}")),
        Err(error) if is_refusal(error.kind()) => Ok(()),
        // A different error does not show that the isolation refuses the action.
        Err(error) => Err(format!(
            "the result of the attempt to {action} is not clear: {error}"
        )),
    }
}

/// On Linux, the isolation hides the objects. On Windows, they are visible, but Windows refuses the access.
fn is_refusal(error: io::ErrorKind) -> bool {
    error == io::ErrorKind::PermissionDenied
        || (cfg!(target_os = "linux") && error == io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local;

    fn software(root: &Path) -> Software {
        private::create_directory(root).unwrap();
        Software {
            launcher: root.join("launcher"),
            private_directory: root.to_owned(),
            local_protocol: local::Address::of_user(|_| Some(root.join("run").into())).unwrap(),
        }
    }

    /// The most important failure test: without isolation, the check must fail.
    #[test]
    fn fails_without_isolation() {
        let root = tempfile::tempdir().unwrap();
        let check = Check::prepare(&software(root.path())).unwrap();
        let mut targets = check.targets().unwrap();
        let cause = attempt(&targets).unwrap_err();
        assert!(cause.contains("private file"), "{cause}");

        // On Windows, a file that does not exist gives no clear result.
        targets.file = root.path().join("missing");
        let result = attempt(&targets);
        if cfg!(windows) {
            assert!(result.unwrap_err().contains("not clear"));
        } else {
            assert!(result.unwrap_err().contains("programs on this computer"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fails_if_the_daemon_is_not_hidden() {
        let root = tempfile::tempdir().unwrap();
        let software = software(root.path());
        let path = software.local_protocol.as_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let _daemon = std::os::unix::net::UnixListener::bind(path).unwrap();
        let check = Check::prepare(&software).unwrap();
        let targets = Targets {
            file: root.path().join("missing"),
            ..check.targets().unwrap()
        };
        assert!(attempt(&targets).unwrap_err().contains("daemon"));
    }

    #[test]
    fn deletes_the_test_file() {
        let root = tempfile::tempdir().unwrap();
        let check = Check::prepare(&software(root.path())).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        drop(check);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
}
