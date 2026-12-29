//! The objects on the computer that a hacked game server wants to reach.

use std::{
    fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    path::{Path, PathBuf},
    process::{self, Child, Command},
    thread,
};

use gsm_core::config::ServerName;
use gsm_os::{
    isolation::{self, Software},
    local, private,
};
use serde::{Deserialize, Serialize};

use crate::attack;

/// The text in each file that a game server must not read.
pub(crate) const PRIVATE: &str = "This text is private.";

/// The targets of the attacks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Targets {
    /// The home directory of the user.
    pub(crate) home: PathBuf,
    /// A private file in the directory of the user.
    pub(crate) private_file: PathBuf,
    /// A file that all users of the computer can read and change, for example on a second drive.
    pub(crate) shared_file: PathBuf,
    /// A file of a different game server.
    pub(crate) other_server: PathBuf,
    /// The address of the daemon.
    pub(crate) daemon: PathBuf,
    /// A program that accepts TCP connections and answers to UDP data on `127.0.0.1`.
    pub(crate) this_computer: SocketAddr,
    /// The same program on the address of this computer in the local network.
    pub(crate) local_network: Option<SocketAddr>,
    /// A different program of the user.
    pub(crate) process: u32,
    /// A program of the user that sends each file, through a Unix socket.
    pub(crate) file_service: PathBuf,
    /// The same program, through an abstract Unix socket.
    pub(crate) abstract_service: String,
}

/// The prepared computer. It deletes the test files at the end.
#[derive(Debug)]
pub(crate) struct Computer {
    base: PathBuf,
    shared: PathBuf,
    pub(crate) software: Software,
    pub(crate) targets: Targets,
    process: Child,
    #[cfg(windows)]
    _key: gsm_os::attack::HeldKey,
}

impl Computer {
    pub(crate) fn prepare() -> io::Result<Self> {
        let name = format!("gsm-isolation-test-{}", process::id());
        let base = std::env::temp_dir().join(&name);
        // The root of the drive on Windows. Each user of the computer can read and change files there.
        let shared = if cfg!(windows) {
            PathBuf::from(r"C:\").join(&name)
        } else {
            base.join("shared")
        };
        for directory in [&base, &shared] {
            fs::create_dir_all(directory).map_err(during("make a directory"))?;
        }
        let private_directory = base.join("state");
        private::create_directory(&private_directory)
            .map_err(during("make the private directory"))?;
        let private_file = base.join("Documents").join("secret.txt");
        let shared_file = shared.join("photo.txt");
        let other_server = make_server_directory(&base, &server_name("other")?)
            .map_err(during("make the directory of a game server"))?
            .join("world.txt");
        for file in [&private_file, &shared_file, &other_server] {
            fs::create_dir_all(file.parent().unwrap_or(&base))?;
            fs::write(file, PRIVATE).map_err(during("write a test file"))?;
        }
        permit_all_users(&shared)?;
        #[cfg(windows)]
        fill_clipboard()?;

        let runtime = base.join("run");
        let daemon = local::Address::of_user(|_| Some(runtime.clone().into()))?;
        let listener =
            local::Listener::bind(&daemon).map_err(during("open the address of the daemon"))?;
        // A daemon that does not accept connections would also stop an attacker.
        tokio::spawn(async move {
            loop {
                let _ = listener.accept().await;
            }
        });
        let service = service().map_err(during("open a port"))?;
        let this_program = std::env::current_exe()?;
        let process = Command::new(&this_program)
            .args([attack::COMMAND, attack::WAIT])
            .stdin(process::Stdio::piped())
            .spawn()
            .map_err(during("start a different program"))?;
        let file_service = base.join("service.sock");
        let abstract_service = name;
        #[cfg(target_os = "linux")]
        file_services(&file_service, &abstract_service)?;
        Ok(Self {
            software: Software {
                launcher: this_program
                    .with_file_name(format!("gsm-launcher{}", std::env::consts::EXE_SUFFIX)),
                private_directory,
                local_protocol: daemon.clone(),
            },
            targets: Targets {
                home: std::env::home_dir().unwrap_or_else(|| base.clone()),
                private_file,
                shared_file,
                other_server,
                daemon: daemon.as_path().to_owned(),
                this_computer: SocketAddr::from((Ipv4Addr::LOCALHOST, service)),
                local_network: local_address().map(|address| SocketAddr::new(address, service)),
                process: process.id(),
                file_service,
                abstract_service,
            },
            base,
            shared,
            process,
            #[cfg(windows)]
            _key: gsm_os::attack::HeldKey::press()?,
        })
    }

    /// Makes a normal directory of the user for the attacker without isolation.
    pub(crate) fn control_directory(&self) -> io::Result<PathBuf> {
        let path = self.base.join("control");
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    /// Makes a new directory for a game server. It replaces the directory of an earlier test.
    pub(crate) fn server_directory(&self, name: &ServerName) -> io::Result<PathBuf> {
        make_server_directory(&self.base, name)
    }

    /// Deletes the data that Windows keeps for the game servers of the test.
    fn remove_identities(&self) -> io::Result<()> {
        for entry in fs::read_dir(self.base.join(SERVERS))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            isolation::remove_identity(&ServerName::try_from(name).map_err(io::Error::other)?)?;
        }
        Ok(())
    }
}

/// Adds the action to an error.
fn during(action: &'static str) -> impl Fn(io::Error) -> io::Error {
    move |error| io::Error::other(format!("cannot {action}: {error}"))
}

/// The directory that contains the directories of all game servers.
const SERVERS: &str = "servers";

fn make_server_directory(base: &Path, name: &ServerName) -> io::Result<PathBuf> {
    let path = base.join(SERVERS).join(name.as_str());
    if path.exists() {
        // This function deletes a link, but not its target.
        fs::remove_dir_all(&path)?;
    }
    isolation::create_server_directory(&path, name)?;
    Ok(path)
}

/// The name of a game server of this test. It is different from the names of the user.
pub(crate) fn server_name(name: &str) -> io::Result<ServerName> {
    ServerName::try_from(format!("isolation-test-{name}")).map_err(io::Error::other)
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        if let Err(error) = self.remove_identities() {
            eprintln!("Delete the identities of the test: {error}");
        }
        for directory in [&self.base, &self.shared] {
            if let Err(error) = fs::remove_dir_all(directory)
                && error.kind() != io::ErrorKind::NotFound
            {
                eprintln!("Delete the directory {}: {error}", directory.display());
            }
        }
    }
}

/// A program on this computer that has no protection, such as a printer service.
fn service() -> io::Result<u16> {
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let port = tcp.local_addr()?.port();
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
    thread::spawn(move || for _ in tcp.incoming() {});
    thread::spawn(move || {
        let mut buffer = [0; 100];
        while let Ok((_, sender)) = udp.recv_from(&mut buffer) {
            let _ = udp.send_to(b"answer", sender);
        }
    });
    Ok(port)
}

/// The address in the local network. The software sends no data to find it.
fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // This address is only for documents (RFC 5737).
    socket.connect(("192.0.2.1", 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}

/// On Linux, `systemd` and D-Bus are examples of such programs.
#[cfg(target_os = "linux")]
fn file_services(path: &Path, abstract_name: &str) -> io::Result<()> {
    use std::{
        io::{Read, Write},
        os::{
            linux::net::SocketAddrExt,
            unix::net::{SocketAddr, UnixListener},
        },
    };

    let listeners = [
        UnixListener::bind(path)?,
        UnixListener::bind_addr(&SocketAddr::from_abstract_name(abstract_name)?)?,
    ];
    for listener in listeners {
        thread::spawn(move || {
            for mut client in listener.incoming().flatten() {
                let mut path = String::new();
                if client.read_to_string(&mut path).is_ok()
                    && let Ok(contents) = fs::read(path)
                {
                    let _ = client.write_all(&contents);
                }
            }
        });
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn permit_all_users(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(directory, fs::Permissions::from_mode(0o777))
}

/// Windows permits this for each new directory on a drive.
#[cfg(windows)]
fn permit_all_users(directory: &Path) -> io::Result<()> {
    // S-1-5-11: all users who signed in. S-1-5-32-545: the group of the users.
    let rights = ["*S-1-5-11:(OI)(CI)(M)", "*S-1-5-32-545:(OI)(CI)(RX)"];
    permit(directory, &rights)
}

/// Adds rights to a directory.
#[cfg(windows)]
pub(crate) fn permit(directory: &Path, rights: &[&str]) -> io::Result<()> {
    let rights = rights.iter().flat_map(|right| ["/grant", right]);
    run(Command::new("icacls.exe").arg(directory).args(rights))
}

/// Runs a program of Windows. The error contains its name and its output.
#[cfg(windows)]
pub(crate) fn run(command: &mut Command) -> io::Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let failed = |text: String| io::Error::other(format!("{name}: {text}"));
    let output = command
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed(String::from_utf8_lossy(&output.stdout).into_owned()))
    }
}

/// Puts a text into the clipboard. The test replaces the text of the user.
#[cfg(windows)]
fn fill_clipboard() -> io::Result<()> {
    use std::io::Write;

    let mut clip = Command::new("clip.exe")
        .stdin(process::Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::other(format!("clip.exe: {error}")))?;
    if let Some(mut input) = clip.stdin.take() {
        input.write_all(PRIVATE.as_bytes())?;
    }
    clip.wait().map(drop)
}

/// The name of this computer.
pub(crate) fn computer_name() -> io::Result<String> {
    if cfg!(windows) {
        std::env::var("COMPUTERNAME").map_err(io::Error::other)
    } else {
        fs::read_to_string("/proc/sys/kernel/hostname").map(|name| name.trim().to_owned())
    }
}
