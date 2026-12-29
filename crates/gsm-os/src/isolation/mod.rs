//! The isolation of game servers (ADR 0011).
//!
//! [`start`] is the only function that starts a game server, and it always uses the isolation.
//! There is no parameter that disables a layer. If a layer is not available, the game server does not start.

mod check;
#[cfg(target_os = "linux")]
pub(crate) mod landlock;
#[cfg(target_os = "linux")]
mod linux;
pub(crate) mod plan;
#[cfg(windows)]
mod windows;

use std::{
    fs,
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use gsm_core::{
    config::{MemoryMib, ServerName},
    game::{ConsoleEncoding, Outgoing},
    text::ConsoleLine,
};
use serde::{Deserialize, Serialize};

use crate::{local, relay::Relay, server_directory::ServerDirectory};
use check::Check;
pub(crate) use check::attempt;
#[cfg(target_os = "linux")]
use linux as platform;
use plan::{Plan, Report};
#[cfg(windows)]
use windows as platform;

pub use platform::Process;

/// The time that the launcher has to examine the isolation.
const CHECK_LIMIT: Duration = Duration::from_secs(60);
/// The time to wait for the exit code of a launcher that sent no correct report.
const EXIT_LIMIT: Duration = Duration::from_secs(1);
const NO_MESSAGE: &str = "the program that makes the isolation stopped without a message";
/// The launcher locks this file in the server directory until the game server ends.
pub(crate) const LOCK: &str = "manager.lock";
/// The maximum size of the report of the launcher.
const MAX_REPORT_BYTES: u64 = 64 * 1024;

/// The parts of our software that the isolation needs.
#[derive(Debug, Clone)]
pub struct Software {
    /// The full path of the program `gsm-launcher`.
    ///
    /// On Windows, all apps must have the right to read it. The directory `Program Files` gives this right.
    pub launcher: PathBuf,
    /// A directory that [`crate::private::create_directory`] made. The game server must not be able to read it.
    pub private_directory: PathBuf,
    /// The address of the running daemon. The game server must not be able to connect to it.
    pub local_protocol: local::Address,
}

/// The game server to start.
#[derive(Debug, Clone)]
pub struct Launch {
    /// The name. On Windows, it gives the game server its own identity.
    pub name: ServerName,
    /// The only directory where the game server can write. It is the current directory of the game server.
    ///
    /// [`create_server_directory`] made it.
    pub directory: PathBuf,
    /// Shows `directory` to the game server as the root of a virtual drive on Windows, for example `R:\`.
    ///
    /// A Java game server needs it. Java reads the names of all parent directories, and Windows refuses this.
    /// On Linux, each game server sees `directory` at a different path. Thus, this value has no effect there.
    pub virtual_drive: bool,
    /// The program. A relative path is in `directory`. An absolute path is an installed program, such as Java.
    pub program: PathBuf,
    /// The arguments of the program.
    pub arguments: Vec<String>,
    /// More directories that the game server can read, for example a Java version in the directory of the user.
    ///
    /// The game server can always read the programs that the operating system permits to all apps.
    pub readable: Vec<PathBuf>,
    /// The port where the game server listens in its isolation.
    ///
    /// With [`Outgoing::Https`] on Linux, no other program on this computer can use this port.
    pub port: u16,
    /// The outgoing connections of the game server.
    pub outgoing: Outgoing,
    /// The maximum memory of all processes of the game server.
    ///
    /// Java needs more memory than its heap. Thus, this limit must be larger than the heap.
    pub memory: MemoryMib,
    /// The encoding in which the game server reads its console commands.
    ///
    /// [`GameServer::console`] always accepts UTF-8. The launcher changes the encoding.
    pub console_encoding: ConsoleEncoding,
    /// How the launcher stops the game server when the daemon ends the console.
    pub stop: Stop,
}

/// How to stop a game server without damage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// The console command.
    pub command: ConsoleLine,
    /// The time that the game server has to save the world.
    pub time_limit: Duration,
}

/// A game server that operates in isolation.
#[derive(Debug)]
pub struct GameServer {
    /// Sends commands to the console, one UTF-8 line for each command. If the daemon closes it, the launcher stops the game server.
    pub console: PipeWriter,
    /// The output of the game server. It is hostile data.
    pub output: BufReader<PipeReader>,
    /// The traffic of the players.
    pub relay: Relay,
    /// The process of the launcher. It ends when the game server ends.
    pub process: Process,
    /// The memory limit.
    pub memory_limit: MemoryLimit,
}

/// The state of the memory limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryLimit {
    /// The operating system limits the memory.
    Active,
    /// This Linux system does not use `systemd`, for example in a container. Tell the user.
    NotAvailable,
}

/// The software did not start the game server.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The data in [`Launch`] or [`Software`] is not correct.
    #[error("the software cannot start the game server: {0}")]
    Incorrect(String),
    /// The operating system does not supply the isolation.
    #[error(
        "the isolation is not available, so the software did not start the game server. Cause: {0}"
    )]
    NotAvailable(String),
    /// The game server could reach something that it must not reach.
    #[error(
        "the isolation does not protect this computer, so the software did not start the game server. Cause: {0}"
    )]
    NotSafe(String),
    /// An earlier process of this game server still uses the server directory.
    #[error(
        "an earlier process of this game server still saves its world. Wait for a minute, and try again"
    )]
    InUse,
    /// The operating system refused an operation.
    #[error("the software cannot {action}: {source}")]
    System {
        /// The operation.
        action: &'static str,
        /// The error of the operating system.
        source: io::Error,
    },
}

/// Makes a [`StartError::System`] from an error of the operating system.
fn failed(action: &'static str) -> impl FnOnce(io::Error) -> StartError {
    move |source| StartError::System { action, source }
}

/// Makes the directory of a new game server. Only the user and this game server can use it.
///
/// Write all files of the game server into this directory after this call. They get the same protection.
///
/// # Errors
///
/// Returns an error if the directory exists, or the error of the operating system.
pub fn create_server_directory(path: &Path, name: &ServerName) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(path)?;
    platform::protect_server_directory(path, name).inspect_err(|_| {
        // The directory is new and empty. The first error is more important.
        let _ = fs::remove_dir(path);
    })
}

/// Tells if a game server uses this directory now, also a game server of an earlier daemon.
///
/// If the daemon stops because of a problem, the game server first saves its world, and then it stops.
/// Use this function before each work with the files. [`start`] does the same check.
///
/// # Errors
///
/// Returns the error of the operating system.
pub fn is_in_use(directory: &ServerDirectory) -> io::Result<bool> {
    let lock = match directory.open_file(Path::new(LOCK)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    match lock.try_lock() {
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Deletes the data that the operating system keeps for the identity of a game server.
///
/// Call this function when the user deletes the game server.
///
/// # Errors
///
/// Returns the error of the operating system.
pub fn remove_identity(name: &ServerName) -> io::Result<()> {
    platform::remove_identity(name)
}

/// Starts a game server in isolation.
///
/// The launcher first examines the isolation. If one check fails, it does not start the game server.
///
/// # Errors
///
/// Returns an error if the isolation is not available or not safe. The game server then does not operate.
pub async fn start(software: &Software, launch: &Launch) -> Result<GameServer, StartError> {
    examine(launch)?;
    let prepare = failed("prepare the isolation check");
    let (_check, targets) = Check::prepare(software)
        .and_then(|check| Ok((check.targets()?, check)))
        .map(|(targets, check)| (check, targets))
        .map_err(prepare)?;
    let isolation = platform::Isolation::prepare(software, launch)?;
    let plan = Plan {
        check: targets,
        relay: isolation.relay_name(),
        directory: isolation.server_directory(),
        program: program(launch, &isolation.server_directory())?,
        arguments: launch.arguments.clone(),
        readable: launch.readable.clone(),
        port: launch.port,
        outgoing: launch.outgoing,
        console_encoding: launch.console_encoding,
        stop: launch.stop.clone(),
    };
    let mut plan = serde_json::to_vec(&plan)
        .map_err(io::Error::from)
        .map_err(failed("write the task of the launcher"))?;
    plan.push(b'\n');
    let ((input, mut console), (output, errors)) = io::pipe()
        .and_then(|input| Ok((input, io::pipe()?)))
        .map_err(failed("make the console of the game server"))?;
    let mut process = isolation.start(software, launch, input, errors)?;
    // An error shows that the launcher does not operate. Its output contains the cause.
    let _ = console.write_all(&plan);
    let output = match confirmed(output).await {
        Ok(output) => output,
        Err(error) => {
            let code = tokio::time::timeout(EXIT_LIMIT, process.wait()).await;
            // The launcher stopped or it does not answer. Its error is more important than this one.
            let _ = process.stop_by_force();
            let _ = process.wait().await;
            return Err(match (error, code) {
                (StartError::NotAvailable(cause), Ok(Ok(code))) if cause == NO_MESSAGE => {
                    StartError::NotAvailable(format!("{cause}. Its exit code is {code:#x}"))
                }
                (error, _) => error,
            });
        }
    };
    Ok(GameServer {
        console,
        output,
        memory_limit: isolation.memory_limit(),
        relay: isolation.into_relay(),
        process,
    })
}

/// Examines the data that a different part of the software supplies.
fn examine(launch: &Launch) -> Result<(), StartError> {
    let incorrect = |message: &str| Err(StartError::Incorrect(message.to_owned()));
    if !launch.directory.is_absolute() || !launch.readable.iter().all(|path| path.is_absolute()) {
        return incorrect("a directory of the game server is not an absolute path");
    }
    let in_directory = launch
        .program
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !launch.program.is_absolute() && !in_directory {
        return incorrect("the program is not in the directory of the game server");
    }
    if launch.arguments.iter().any(|text| text.contains('\0')) {
        return incorrect("an argument contains a character that is not permitted");
    }
    Ok(())
}

/// Reads the report of the launcher. The game server starts only after a report without an error.
async fn confirmed(output: PipeReader) -> Result<BufReader<PipeReader>, StartError> {
    let read = tokio::task::spawn_blocking(move || {
        let mut output = BufReader::new(output);
        let mut line = Vec::new();
        output
            .by_ref()
            .take(MAX_REPORT_BYTES)
            .read_until(b'\n', &mut line)
            .and_then(|_| {
                let report = serde_json::from_slice(&line);
                if report.is_err() {
                    // The launcher did not start. This text is the error of the program that starts it.
                    output
                        .by_ref()
                        .take(MAX_REPORT_BYTES)
                        .read_to_end(&mut line)?;
                }
                // Programs of Windows write in the language of the user, and often not in UTF-8.
                let text = String::from_utf8_lossy(&line).into_owned();
                Ok((output, text, report))
            })
    });
    let (output, text, report) = tokio::time::timeout(CHECK_LIMIT, read)
        .await
        .map_err(|_| StartError::NotAvailable("the isolation check did not end".to_owned()))?
        .map_err(io::Error::other)
        .flatten()
        .map_err(failed("read the result of the isolation check"))?;
    match report {
        Ok(Report::Confirmed) => Ok(output),
        Ok(Report::InUse) => Err(StartError::InUse),
        Ok(Report::NotAvailable { cause }) => Err(StartError::NotAvailable(cause)),
        Ok(Report::NotSafe { cause }) => Err(StartError::NotSafe(cause)),
        Err(_) if text.trim().is_empty() => Err(StartError::NotAvailable(NO_MESSAGE.to_owned())),
        Err(_) => Err(StartError::NotAvailable(text.trim().to_owned())),
    }
}

/// The path of the program for the launcher. `directory` is the server directory as the launcher sees it.
fn program(launch: &Launch, directory: &Path) -> Result<PathBuf, StartError> {
    if launch.program.is_absolute() {
        installed_program(&launch.program)
    } else {
        Ok(directory.join(&launch.program))
    }
}

/// The path of a program that is installed on this computer, without links.
fn installed_program(path: &Path) -> Result<PathBuf, StartError> {
    #[cfg(target_os = "linux")]
    let result = path.canonicalize();
    // A canonical path on Windows starts with `\\?\`. Many programs cannot use such a path.
    #[cfg(windows)]
    let result = path.metadata().map(|_| path.to_owned());
    result.map_err(failed("find the program of the game server"))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn launch() -> Launch {
        #[cfg(windows)]
        let directory = r"C:\servers\a".into();
        #[cfg(target_os = "linux")]
        let directory = "/home/a/servers/a".into();
        Launch {
            name: ServerName::try_from("a".to_owned()).unwrap(),
            directory,
            virtual_drive: false,
            program: "server".into(),
            arguments: vec!["-port".to_owned(), "7777".to_owned()],
            readable: Vec::new(),
            port: 7777,
            outgoing: Outgoing::None,
            memory: MemoryMib::try_from(2048).unwrap(),
            console_encoding: ConsoleEncoding::Utf8,
            stop: Stop {
                command: "exit".parse().unwrap(),
                time_limit: Duration::from_secs(5),
            },
        }
    }

    #[test]
    fn rejects_incorrect_data() {
        assert!(examine(&launch()).is_ok());
        let changes: [fn(&mut Launch); 5] = [
            |launch| launch.directory = "servers/a".into(),
            |launch| launch.readable = vec!["java".into()],
            |launch| launch.program = "../other/server".into(),
            |launch| launch.program = "./../server".into(),
            |launch| launch.arguments = vec!["a\0b".to_owned()],
        ];
        for (number, change) in changes.iter().enumerate() {
            let mut launch = launch();
            change(&mut launch);
            assert!(examine(&launch).is_err(), "{number}");
        }
    }

    async fn report(text: &[u8]) -> Result<String, StartError> {
        let (reader, mut writer) = io::pipe().unwrap();
        let text = text.to_vec();
        // The pipe is smaller than the longest text. A reader that stops early gives an error here.
        std::thread::spawn(move || writer.write_all(&text));
        let mut rest = String::new();
        confirmed(reader).await?.read_to_string(&mut rest).unwrap();
        Ok(rest)
    }

    #[tokio::test]
    async fn only_a_correct_report_starts_the_server() {
        let confirmed = b"{\"isolation\":\"confirmed\"}\nFirst line of the server\n";
        assert_eq!(
            report(confirmed).await.unwrap(),
            "First line of the server\n"
        );
        let not_safe = b"{\"isolation\":\"not-safe\",\"cause\":\"x\"}\n";
        assert!(matches!(report(not_safe).await, Err(StartError::NotSafe(cause)) if cause == "x"));
        let in_use = b"{\"isolation\":\"in-use\"}\n";
        assert!(matches!(report(in_use).await, Err(StartError::InUse)));
        for text in [
            &b""[..],
            b"bwrap: No permissions to create new namespace\n",
            b"{\"isolation\":\"other\"}\n",
            b"\xff\n",
            &vec![b'a'; 200_000],
        ] {
            assert!(report(text).await.is_err());
        }
        // A message in the code page of a computer with the Portuguese language.
        let error = report(b"Opera\xe7\xe3o inv\xe1lida\n").await.unwrap_err();
        assert!(error.to_string().contains("Opera"), "{error}");
    }
}
