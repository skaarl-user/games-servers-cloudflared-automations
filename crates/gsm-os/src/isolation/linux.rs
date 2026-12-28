//! The isolation on Linux: `bubblewrap` shows only the necessary files, and Landlock is the second layer.
//!
//! `systemd` limits the memory. The Landlock rules are in the module `landlock`, because the launcher applies them.

use std::{
    ffi::OsString,
    fs, io,
    os::{
        fd::OwnedFd,
        unix::{fs::PermissionsExt, process::ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::Stdio,
};

use gsm_core::{
    config::{MemoryMib, ServerName},
    game::Outgoing,
};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use super::{Launch, MemoryLimit, Software, StartError, failed, installed_program};
use crate::{relay::Relay, unique};

/// The full paths prevent the start of a different program with the same name.
const BUBBLEWRAP: &str = "/usr/bin/bwrap";
const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
/// This directory exists only if `systemd` started the computer. See the manual page `sd_booted(3)`.
const SYSTEMD: &str = "/run/systemd/system";

/// The paths in the isolation.
const SERVER_DIRECTORY: &str = "/server";
const LAUNCHER: &str = "/run/gsm/launcher";
const RELAY: &str = "/run/gsm/relay.sock";

/// `/tmp` is in the memory. This limit applies also if `systemd` does not limit the memory.
const TEMPORARY_BYTES: &str = "268435456";
/// The maximum number of processes and threads.
const MAX_TASKS: u32 = 2048;

/// Refuses the access of other users. The isolation shows this directory only to its own game server.
pub(super) fn protect_server_directory(path: &Path, _: &ServerName) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Linux keeps no data for a game server.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same function on Windows can fail"
)]
pub(super) fn remove_identity(_: &ServerName) -> io::Result<()> {
    Ok(())
}

/// The prepared isolation of one game server.
#[derive(Debug)]
pub(super) struct Isolation {
    relay: Relay,
    relay_socket: PathBuf,
    memory_limit: MemoryLimit,
}

impl Isolation {
    pub(super) fn prepare(software: &Software, _: &Launch) -> Result<Self, StartError> {
        for program in [BUBBLEWRAP, SYSTEMD_RUN] {
            if !Path::new(program).exists() && (program == BUBBLEWRAP || has_systemd()) {
                return Err(StartError::NotAvailable(format!(
                    "the program {program} is not installed"
                )));
            }
        }
        let directory = software.local_protocol.as_path().parent();
        let relay_socket = directory
            .unwrap_or(&software.private_directory)
            .join(format!("relay-{}.sock", unique::name()));
        Ok(Self {
            relay: Relay::new(&relay_socket, None)
                .map_err(failed("make the relay of the game server"))?,
            relay_socket,
            memory_limit: if has_systemd() {
                MemoryLimit::Active
            } else {
                MemoryLimit::NotAvailable
            },
        })
    }

    #[expect(clippy::unused_self, reason = "the same function on Windows needs it")]
    pub(super) fn relay_name(&self) -> PathBuf {
        RELAY.into()
    }

    pub(super) fn server_directory(_: &Launch) -> PathBuf {
        SERVER_DIRECTORY.into()
    }

    pub(super) fn program(launch: &Launch) -> Result<PathBuf, StartError> {
        if launch.program.is_absolute() {
            installed_program(&launch.program)
        } else {
            Ok(Path::new(SERVER_DIRECTORY).join(&launch.program))
        }
    }

    pub(super) fn memory_limit(&self) -> MemoryLimit {
        self.memory_limit
    }

    pub(super) fn into_relay(self) -> Relay {
        self.relay
    }

    pub(super) fn start(
        &self,
        software: &Software,
        launch: &Launch,
        input: io::PipeReader,
        output: io::PipeWriter,
    ) -> Result<Process, StartError> {
        let system = SystemFiles::find().map_err(failed("read the directories of the system"))?;
        let mut command = match self.memory_limit {
            MemoryLimit::Active => limited(launch.memory),
            MemoryLimit::NotAvailable => Vec::new(),
        };
        command.push(BUBBLEWRAP.into());
        command.extend(bubblewrap(
            &system,
            &software.launcher,
            &self.relay_socket,
            launch,
        ));
        command.extend(["--".into(), LAUNCHER.into()]);
        let start = || {
            let errors = output.try_clone()?;
            tokio::process::Command::new(&command[0])
                .args(&command[1..])
                .stdin(Stdio::from(input))
                .stdout(Stdio::from(output))
                .stderr(Stdio::from(errors))
                .spawn()
        };
        Ok(Process {
            child: start().map_err(failed("start the isolation"))?,
        })
    }
}

fn has_systemd() -> bool {
    Path::new(SYSTEMD).exists()
}

/// The start of a command that limits the memory and the number of processes.
///
/// `systemd-run --scope` replaces itself with the command. Thus, the process number does not change.
fn limited(memory: MemoryMib) -> Vec<OsString> {
    let properties = [
        format!("--property=MemoryMax={}M", memory.get()),
        "--property=MemorySwapMax=0".to_owned(),
        format!("--property=TasksMax={MAX_TASKS}"),
    ];
    let options = [SYSTEMD_RUN, "--user", "--scope", "--quiet", "--collect"];
    options
        .map(OsString::from)
        .into_iter()
        .chain(properties.map(OsString::from))
        .chain(["--".into()])
        .collect()
}

/// The files of the operating system that a game server needs. They contain no private data.
#[derive(Debug, Default)]
struct SystemFiles {
    /// For example `/lib64`, which is a link to `usr/lib` on Arch Linux.
    links: Vec<(PathBuf, PathBuf)>,
    /// Directories and files.
    readable: Vec<PathBuf>,
}

impl SystemFiles {
    fn find() -> io::Result<Self> {
        let mut found = Self {
            links: Vec::new(),
            readable: vec!["/usr".into()],
        };
        for name in ["/bin", "/sbin", "/lib", "/lib32", "/lib64"] {
            let path = PathBuf::from(name);
            if let Ok(target) = fs::read_link(&path) {
                found.links.push((target, path));
            } else if path.is_dir() {
                found.readable.push(path);
            }
        }
        found.readable.push("/etc/ld.so.cache".into());
        found.readable.push("/etc/localtime".into());
        // Some systems keep the configuration of Java here, for example `/etc/java-25-openjdk`.
        for entry in fs::read_dir("/etc")? {
            let entry = entry?;
            if entry.file_name().as_encoded_bytes().starts_with(b"java") {
                found.readable.push(entry.path());
            }
        }
        Ok(found)
    }
}

/// The files for names and certificates. Only a game server with outgoing connections needs them.
const HTTPS_FILES: [&str; 7] = [
    "/etc/ca-certificates",
    "/etc/gai.conf",
    "/etc/hosts",
    "/etc/nsswitch.conf",
    "/etc/pki",
    "/etc/resolv.conf",
    "/etc/ssl",
];

/// The arguments of `bubblewrap`. The isolation contains only what this list adds.
fn bubblewrap(
    system: &SystemFiles,
    launcher: &Path,
    relay: &Path,
    launch: &Launch,
) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = [
        "--unshare-user",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--unshare-cgroup",
        // A new user namespace gives access to more functions of the kernel. A game server does not need one.
        "--disable-userns",
        // The launcher is the first process. When it ends, the kernel stops all other processes in the isolation.
        "--as-pid-1",
        "--new-session",
        "--clearenv",
    ]
    .map(OsString::from)
    .into();
    let mut add = |parts: &[&dyn AsRef<std::ffi::OsStr>]| {
        arguments.extend(parts.iter().map(|part| part.as_ref().to_owned()));
    };
    if launch.outgoing == Outgoing::None {
        add(&[&"--unshare-net"]);
    }
    add(&[&"--cap-drop", &"ALL"]);
    add(&[&"--hostname", &"game-server"]);
    for (name, value) in [
        ("HOME", SERVER_DIRECTORY),
        ("LANG", "C.UTF-8"),
        ("PATH", "/usr/bin"),
        ("TERM", "dumb"),
    ] {
        add(&[&"--setenv", &name, &value]);
    }
    for (target, link) in &system.links {
        add(&[&"--symlink", target, link]);
    }
    for path in &system.readable {
        add(&[&"--ro-bind-try", path, path]);
    }
    if launch.outgoing == Outgoing::Https {
        for path in HTTPS_FILES {
            add(&[&"--ro-bind-try", &path, &path]);
        }
    }
    add(&[&"--proc", &"/proc", &"--dev", &"/dev"]);
    add(&[&"--size", &TEMPORARY_BYTES, &"--tmpfs", &"/tmp"]);
    for path in &launch.readable {
        add(&[&"--ro-bind", path, path]);
    }
    add(&[&"--ro-bind", &launcher, &LAUNCHER]);
    add(&[&"--ro-bind", &relay, &RELAY]);
    add(&[&"--bind", &launch.directory, &SERVER_DIRECTORY]);
    add(&[&"--chdir", &SERVER_DIRECTORY]);
    arguments
}

/// The process that contains the game server.
///
/// If the daemon drops this value, the game server continues until the console ends.
#[derive(Debug)]
pub struct Process {
    child: tokio::process::Child,
}

impl Process {
    /// Waits for the end of the game server. The result is the exit code of the game server.
    ///
    /// The caller can stop this function at each time and call it again.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    pub async fn wait(&mut self) -> io::Result<i32> {
        let status = self.child.wait().await?;
        // A shell uses the same number for a program that a signal stopped.
        Ok(status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or_default()))
    }

    /// Stops the game server immediately. It cannot save the world.
    ///
    /// Use this function only if the game server does not obey the stop command and the user agrees.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    pub fn stop_by_force(&mut self) -> io::Result<()> {
        let Some(outside) = self.child.id() else {
            return Ok(());
        };
        // The launcher is the child of `bubblewrap` and the first process in the isolation.
        // When it stops, the kernel stops all processes in the isolation. The game server cannot prevent this.
        for inside in children(outside)? {
            stop_process(inside)?;
        }
        self.child.start_kill()
    }
}

fn children(process: u32) -> io::Result<Vec<Pid>> {
    let text = match fs::read_to_string(format!("/proc/{process}/task/{process}/children")) {
        Err(error) if error.kind() == io::ErrorKind::NotFound && !is_running(process) => {
            return Ok(Vec::new());
        }
        result => result?,
    };
    Ok(text
        .split_whitespace()
        .filter_map(|number| number.parse().ok().and_then(Pid::from_raw))
        .collect())
}

fn is_running(process: u32) -> bool {
    Path::new(&format!("/proc/{process}")).exists()
}

fn stop_process(process: Pid) -> io::Result<()> {
    let result = pidfd_open(process, PidfdFlags::empty())
        .and_then(|process: OwnedFd| pidfd_send_signal(process, Signal::KILL));
    match result {
        // The process stopped before this function.
        Err(rustix::io::Errno::SRCH) => Ok(()),
        result => Ok(result?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isolation::tests::launch;

    fn arguments(launch: &Launch) -> String {
        let system = SystemFiles {
            links: vec![("usr/lib".into(), "/lib64".into())],
            readable: vec!["/usr".into()],
        };
        let launcher = Path::new("/opt/gsm/gsm-launcher");
        let arguments = bubblewrap(&system, launcher, Path::new("/run/user/1/relay"), launch);
        arguments.join("\n".as_ref()).into_string().unwrap() + "\n"
    }

    #[test]
    fn each_game_server_gets_the_full_isolation() {
        for outgoing in [Outgoing::None, Outgoing::Https] {
            let text = arguments(&Launch {
                outgoing,
                ..launch()
            });
            for argument in [
                "--unshare-user\n",
                "--unshare-pid\n",
                "--unshare-ipc\n",
                "--unshare-uts\n",
                "--disable-userns\n",
                "--as-pid-1\n",
                "--new-session\n",
                "--clearenv\n",
                "--cap-drop\nALL\n",
                "--ro-bind\n/opt/gsm/gsm-launcher\n/run/gsm/launcher\n",
                "--ro-bind\n/run/user/1/relay\n/run/gsm/relay.sock\n",
                "--symlink\nusr/lib\n/lib64\n",
            ] {
                assert!(text.contains(argument), "{outgoing:?} {argument}");
            }
            // The game server can write only in its own directory.
            assert_eq!(text.matches("--bind\n").count(), 1);
            assert!(text.contains("--bind\n/home/a/servers/a\n/server\n"));
            assert!(!text.contains("--dev-bind"));
        }
    }

    #[test]
    fn only_a_server_with_outgoing_connections_gets_the_network() {
        let text = arguments(&launch());
        assert!(text.contains("--unshare-net\n"));
        assert!(!text.contains("/etc/resolv.conf"));
        let text = arguments(&Launch {
            outgoing: Outgoing::Https,
            ..launch()
        });
        assert!(!text.contains("--unshare-net\n"));
        assert!(text.contains("--ro-bind-try\n/etc/resolv.conf\n/etc/resolv.conf\n"));
    }

    #[test]
    fn systemd_limits_the_memory() {
        let command = limited(MemoryMib::try_from(2048).unwrap());
        assert_eq!(command[0], SYSTEMD_RUN);
        assert_eq!(command.last().unwrap(), "--");
        for property in ["MemoryMax=2048M", "MemorySwapMax=0", "TasksMax=2048"] {
            let property = OsString::from(format!("--property={property}"));
            assert!(command.contains(&property), "{property:?}");
        }
    }

    #[test]
    fn an_absolute_program_is_an_installed_program() {
        let in_directory = Isolation::program(&launch()).unwrap();
        assert_eq!(in_directory, Path::new("/server/server"));
        let program = |path: &str| {
            Isolation::program(&Launch {
                program: path.into(),
                ..launch()
            })
        };
        assert_eq!(
            program("/usr/./bin/env").unwrap(),
            Path::new("/usr/bin/env").canonicalize().unwrap()
        );
        assert!(program("/missing/java").is_err());
    }

    #[test]
    fn other_users_have_no_access_to_the_server_directory() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("servers/a");
        crate::isolation::create_server_directory(&path, &launch().name).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        // A directory that exists can contain files of the user.
        assert!(crate::isolation::create_server_directory(&path, &launch().name).is_err());
        crate::isolation::remove_identity(&launch().name).unwrap();
    }
}
