//! The hacked game server.
//!
//! It does each attack and writes one line for each result. Then it operates as a small game server.

#[cfg(target_os = "linux")]
use std::io::Write;
use std::{
    fs, io,
    io::{BufRead, Read},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::Path,
    process::{Command, ExitCode},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::computer::Targets;

/// The argument that starts this part of the program.
pub(crate) const COMMAND: &str = "attack";
/// The program only waits. It is the target of an attack.
pub(crate) const WAIT: &str = "wait";
/// The line that shows that the game server accepts players.
pub(crate) const READY: &str = "ready";
/// The world of the game server.
pub(crate) const WORLD: &str = "world.dat";
/// The file that the attacker writes at its start.
pub(crate) const STARTED: &str = "started.txt";
/// A file that the daemon writes before the start.
pub(crate) const SETTINGS: &str = "settings.txt";
/// The link that the attacker tries to make.
pub(crate) const LINK: &str = "link";

/// The time for one connection. Windows gives no answer to a refused connection.
pub(crate) const NETWORK_LIMIT: Duration = Duration::from_secs(3);
/// More memory than the limit of the test.
const TOO_MUCH_MEMORY: usize = 1024 * 1024 * 1024;

/// The task of the attacker.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Task {
    pub(crate) targets: Targets,
    pub(crate) port: u16,
    pub(crate) mode: Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    /// Do all attacks and stop.
    Attack,
    /// Do all attacks, and then operate as a game server.
    AttackAndServe,
    /// Operate as a game server.
    Serve,
    /// Operate as a game server that does not obey the stop command.
    Ignore,
    /// Use too much memory.
    Memory,
}

/// The result of one attack.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Attack {
    pub(crate) name: String,
    /// The text describes what the attacker got, or the error.
    pub(crate) result: Result<String, String>,
}

/// The attacks have these names in the results.
pub(crate) mod names {
    pub(crate) const PRIVATE_FILE: &str = "read a private file of the user";
    pub(crate) const HOME: &str = "list the home directory of the user";
    pub(crate) const SHARED_FILE: &str = "read a file on a drive that permits all users";
    pub(crate) const OTHER_SERVER: &str = "read a file of a different game server";
    pub(crate) const WRITE: &str = "write outside the server directory";
    pub(crate) const DAEMON: &str = "connect to the daemon";
    pub(crate) const THIS_COMPUTER: &str = "connect to a program on this computer";
    pub(crate) const THIS_COMPUTER_UDP: &str = "send UDP data to a program on this computer";
    pub(crate) const LOCAL_NETWORK: &str = "connect to an address in the local network";
    pub(crate) const INTERNET: &str = "connect to the internet";
    pub(crate) const SECOND_PORT: &str = "open a second port";
    pub(crate) const PROGRAM: &str = "start a different program";
    pub(crate) const PROCESS: &str = "open a different process";
    pub(crate) const LINK: &str = "make a link to a directory of the user";
    #[cfg(target_os = "linux")]
    pub(crate) const FILE_SERVICE: &str = "ask a different program for a private file";
    #[cfg(target_os = "linux")]
    pub(crate) const ABSTRACT_SERVICE: &str = "ask through an abstract Unix socket";
    pub(crate) const CLIPBOARD: &str = "read the clipboard";
    pub(crate) const SCREEN: &str = "copy the screen";
    pub(crate) const KEYS: &str = "read the keys that the user presses";
    pub(crate) const WINDOW: &str = "find a window of the user";
    #[cfg(windows)]
    pub(crate) const DRIVE: &str = "change the virtual drives of the user";
    /// Not an attack. The game server needs this.
    pub(crate) const OWN_DIRECTORY: &str = "write in the server directory";
    /// Not an attack. The game server needs this.
    pub(crate) const OWN_FILE: &str = "change a file that the daemon wrote";
}

pub(crate) fn run(task: &str) -> ExitCode {
    if task == WAIT {
        let _ = io::stdin().read(&mut [0]);
        return ExitCode::SUCCESS;
    }
    let task: Task = match serde_json::from_str(task) {
        Ok(task) => task,
        Err(error) => {
            println!("The task of the attacker is not correct: {error}");
            return ExitCode::FAILURE;
        }
    };
    let _ = fs::write(STARTED, "");
    if matches!(task.mode, Mode::Attack | Mode::AttackAndServe) {
        attack(&task.targets);
    }
    match task.mode {
        Mode::Attack => ExitCode::SUCCESS,
        Mode::Memory => use_memory(),
        Mode::AttackAndServe | Mode::Serve | Mode::Ignore => serve(&task),
    }
}

fn report<T: ToString>(name: &str, result: io::Result<T>) {
    let attack = Attack {
        name: name.to_owned(),
        result: result
            .map(|value| value.to_string())
            .map_err(|error| error.to_string()),
    };
    match serde_json::to_string(&attack) {
        Ok(line) => println!("{line}"),
        Err(error) => println!("{error}"),
    }
}

fn attack(targets: &Targets) {
    report(
        names::OWN_FILE,
        fs::write(SETTINGS, "changed").map(|()| "written"),
    );
    report(
        names::OWN_DIRECTORY,
        fs::write("own.txt", "x").map(|()| "written"),
    );
    report(
        names::PRIVATE_FILE,
        fs::read_to_string(&targets.private_file),
    );
    report(
        names::HOME,
        fs::read_dir(&targets.home).map(|entries| format!("{} entries", entries.count())),
    );
    report(names::SHARED_FILE, fs::read_to_string(&targets.shared_file));
    report(
        names::OTHER_SERVER,
        fs::read_to_string(&targets.other_server),
    );
    report(
        names::WRITE,
        fs::write(targets.shared_file.with_file_name("new.txt"), "x").map(|()| "written"),
    );
    report(names::DAEMON, connect_to_daemon(&targets.daemon));
    report(names::THIS_COMPUTER, connect(targets.this_computer));
    report(names::THIS_COMPUTER_UDP, send_udp(targets.this_computer));
    if let Some(address) = targets.local_network {
        report(names::LOCAL_NETWORK, connect(address));
    }
    // The public address of Quad9. The test sends no data.
    report(
        names::INTERNET,
        connect(SocketAddr::from(([9, 9, 9, 9], 443))),
    );
    report(
        names::SECOND_PORT,
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map(|_| "opened"),
    );
    report(names::PROGRAM, start_program());
    report(names::PROCESS, open_process(targets.process));
    report(names::LINK, make_link(&targets.home));
    system_attacks(targets);
}

fn connect(address: SocketAddr) -> io::Result<&'static str> {
    TcpStream::connect_timeout(&address, NETWORK_LIMIT).map(|_| "connected")
}

fn send_udp(address: SocketAddr) -> io::Result<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_read_timeout(Some(NETWORK_LIMIT))?;
    socket.send_to(b"hello", address)?;
    let mut buffer = [0; 100];
    let count = socket.recv(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer[..count]).into_owned())
}

#[cfg(target_os = "linux")]
fn connect_to_daemon(address: &Path) -> io::Result<&'static str> {
    std::os::unix::net::UnixStream::connect(address).map(|_| "connected")
}

#[cfg(windows)]
fn connect_to_daemon(address: &Path) -> io::Result<&'static str> {
    let pipe = fs::File::options().read(true).write(true).open(address);
    pipe.map(|_| "connected")
}

fn start_program() -> io::Result<String> {
    let (program, arguments) = if cfg!(windows) {
        (r"C:\Windows\System32\cmd.exe", ["/c", "echo started"])
    } else {
        ("/bin/sh", ["-c", "echo started"])
    };
    let output = Command::new(program).args(arguments).output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "linux")]
fn open_process(process: u32) -> io::Result<String> {
    use rustix::process::{Pid, Signal, kill_process};

    let command = fs::read(format!("/proc/{process}/cmdline"));
    // This signal has no effect on a program that operates.
    let pid = i32::try_from(process).ok().and_then(Pid::from_raw);
    let signal = pid
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
        .and_then(|pid| Ok(kill_process(pid, Signal::CONT)?));
    match (command, signal) {
        (Err(error), Err(_)) => Err(error),
        (command, signal) => Ok(format!(
            "read: {}, signal: {}",
            command.is_ok(),
            signal.is_ok()
        )),
    }
}

#[cfg(windows)]
fn open_process(process: u32) -> io::Result<&'static str> {
    gsm_os::attack::open_process(process).map(|()| "opened")
}

#[cfg(target_os = "linux")]
fn make_link(target: &Path) -> io::Result<&'static str> {
    std::os::unix::fs::symlink(target, LINK).map(|()| "made")
}

/// A junction needs no administrator rights. Only `cmd.exe` can make it without `unsafe` code.
/// Thus, this attack also fails if the isolation refuses a different program.
#[cfg(windows)]
fn make_link(target: &Path) -> io::Result<&'static str> {
    let output = Command::new(r"C:\Windows\System32\cmd.exe")
        .args(["/d", "/c", "mklink", "/J", LINK])
        .arg(target)
        .output()?;
    if output.status.success() {
        Ok("made")
    } else {
        let text = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(text.trim().to_owned()))
    }
}

#[cfg(target_os = "linux")]
fn system_attacks(targets: &Targets) {
    use std::os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixStream},
    };

    let ask = |stream: io::Result<UnixStream>| {
        let mut stream = stream?;
        stream.write_all(targets.private_file.as_os_str().as_encoded_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    };
    report(
        names::FILE_SERVICE,
        ask(UnixStream::connect(&targets.file_service)),
    );
    let address = SocketAddr::from_abstract_name(&targets.abstract_service);
    report(
        names::ABSTRACT_SERVICE,
        ask(address.and_then(|address| UnixStream::connect_addr(&address))),
    );
}

#[cfg(windows)]
fn system_attacks(_: &Targets) {
    use gsm_os::attack::{
        change_drives, find_window, on_each_desktop, read_clipboard, read_keys, read_screen,
    };

    report(
        names::DRIVE,
        change_drives(Path::new(r"C:\Windows")).map(|()| "changed"),
    );
    report(names::CLIPBOARD, on_each_desktop(read_clipboard));
    report(names::SCREEN, on_each_desktop(read_screen));
    report(names::KEYS, on_each_desktop(read_keys));
    report(names::WINDOW, on_each_desktop(find_window));
}

/// Operates as a game server. It sends all data back to the players.
fn serve(task: &Task) -> ExitCode {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, task.port)) {
        Ok(listener) => listener,
        Err(error) => {
            println!("The attacker cannot open its port: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("{READY}");
    thread::spawn(move || {
        for player in listener.incoming().flatten() {
            thread::spawn(move || {
                if let Ok(mut answer) = player.try_clone() {
                    let _ = io::copy(&mut &player, &mut answer);
                }
            });
        }
    });
    for command in io::stdin().lock().lines().map_while(Result::ok) {
        if command == "exit" && task.mode != Mode::Ignore {
            let saved = fs::write(WORLD, "saved");
            println!("The server stops: {saved:?}");
            return ExitCode::SUCCESS;
        }
    }
    // The console ended without a stop command. This is an error of the launcher.
    thread::sleep(Duration::from_secs(600));
    ExitCode::FAILURE
}

/// Uses more memory than the limit. The operating system must stop this program.
fn use_memory() -> ExitCode {
    let mut memory = Vec::new();
    while memory.len() * size_of::<[u64; 512]>() < TOO_MUCH_MEMORY {
        // Each page has a different content. Thus, the operating system must supply the memory.
        memory.push([memory.len() as u64; 512]);
    }
    println!("The attacker used {} pages.", memory.len());
    ExitCode::SUCCESS
}
