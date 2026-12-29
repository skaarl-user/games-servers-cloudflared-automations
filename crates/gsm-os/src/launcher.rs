//! The functions of the program `gsm-launcher`. It is the first program in the isolation of a game server.
//!
//! The launcher has no more rights than the game server. Thus, a defect in the launcher does not open the isolation.

use std::{
    borrow::Cow,
    fs::{File, TryLockError},
    io::{self, BufRead, PipeWriter, Write},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use gsm_core::game::ConsoleEncoding;

use crate::{
    isolation::{
        LOCK, attempt,
        plan::{Plan, Report},
    },
    relay,
};

/// The maximum size of the task.
const MAX_TASK_BYTES: u64 = 1024 * 1024;

/// The task that the daemon gives to the launcher.
#[derive(Debug)]
pub struct Task(Plan);

impl Task {
    /// Reads the task from the first line of the input. The other lines are commands for the game server.
    ///
    /// # Errors
    ///
    /// Returns an error if the daemon did not start this program.
    pub fn read(input: impl BufRead) -> io::Result<Self> {
        let mut line = String::new();
        input.take(MAX_TASK_BYTES).read_line(&mut line)?;
        Ok(Self(serde_json::from_str(&line)?))
    }

    /// Applies the last layer of the isolation, examines the isolation, and sends the report to the daemon.
    ///
    /// Call this function before the program starts a second thread.
    /// Start the game server only if the result is [`Ready`].
    ///
    /// # Errors
    ///
    /// Returns an error if the isolation is not correct. Stop the program then.
    pub fn examine_isolation(self) -> io::Result<Ready> {
        // Two game servers in one directory would damage the world.
        let lock = lock(&self.0.directory);
        let report = match &lock {
            Ok(_) => self.isolate(),
            Err(TryLockError::WouldBlock) => Report::InUse,
            Err(TryLockError::Error(error)) => Report::NotAvailable {
                cause: format!("the server directory cannot be locked: {error}"),
            },
        };
        let mut line = serde_json::to_vec(&report)?;
        line.push(b'\n');
        let mut output = io::stdout().lock();
        output.write_all(&line)?;
        output.flush()?;
        match (report, lock) {
            (Report::Confirmed, Ok(lock)) => Ok(Ready {
                plan: self.0,
                _lock: lock,
            }),
            _ => Err(io::Error::other("the isolation is not correct")),
        }
    }

    fn isolate(&self) -> Report {
        #[cfg(target_os = "linux")]
        if let Err(error) = crate::isolation::landlock::apply(&self.0) {
            return Report::NotAvailable {
                cause: error.to_string(),
            };
        }
        match attempt(&self.0.check) {
            Ok(()) => Report::Confirmed,
            Err(cause) => Report::NotSafe { cause },
        }
    }
}

/// Locks the server directory. The operating system removes the lock when the launcher ends.
fn lock(directory: &Path) -> Result<File, TryLockError> {
    let mut options = File::options();
    let file = options
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join(LOCK))
        .map_err(TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

/// The proof that the isolation is correct. Only [`Task::examine_isolation`] makes this value.
#[derive(Debug)]
pub struct Ready {
    plan: Plan,
    _lock: File,
}

impl Ready {
    /// Starts the game server in the isolation of the launcher.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    pub fn start_server(&self) -> io::Result<Server> {
        let (input, console) = io::pipe()?;
        let console = Console {
            input: Arc::new(Mutex::new(console)),
            encoding: self.plan.console_encoding,
            stop_command: format!("{}\n", self.plan.stop.command.as_str()),
            time_limit: self.plan.stop.time_limit,
        };
        Ok(Server {
            process: start(&self.plan, input)?,
            console,
        })
    }

    /// Carries the traffic of the players. This function ends with an error when the daemon stops.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection to the daemon.
    pub async fn carry_traffic(&self) -> io::Result<()> {
        relay::run_in_isolation(self.plan.relay.clone(), self.plan.port).await
    }
}

#[cfg(target_os = "linux")]
fn start(plan: &Plan, input: io::PipeReader) -> io::Result<ServerProcess> {
    std::process::Command::new(&plan.program)
        .args(&plan.arguments)
        .current_dir(&plan.directory)
        .stdin(input)
        .spawn()
}

#[cfg(windows)]
fn start(plan: &Plan, input: io::PipeReader) -> io::Result<ServerProcess> {
    use std::os::windows::io::AsHandle;

    crate::system::Program {
        path: &plan.program,
        arguments: &plan.arguments,
        directory: &plan.directory,
        input: input.into(),
        output: io::stdout().as_handle().try_clone_to_owned()?,
        kind: crate::system::Kind::GameServer,
    }
    .start()
}

#[cfg(target_os = "linux")]
type ServerProcess = std::process::Child;
#[cfg(windows)]
type ServerProcess = crate::system::Process;

/// The game server.
#[derive(Debug)]
pub struct Server {
    process: ServerProcess,
    console: Console,
}

impl Server {
    /// The console of the game server.
    #[must_use]
    pub fn console(&self) -> Console {
        self.console.clone()
    }

    /// Waits until the game server ends. The result is its exit code.
    ///
    /// The launcher is the first process in the isolation. Thus, it must also remove the results of other processes.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    #[cfg(target_os = "linux")]
    pub fn wait(self) -> io::Result<i32> {
        use rustix::process::{Pid, WaitOptions, wait};

        let server = Pid::from_child(&self.process);
        loop {
            match wait(WaitOptions::empty()) {
                Ok(Some((process, status))) if process == server => {
                    // A shell uses the same number for a program that a signal stopped.
                    let signal = status.terminating_signal().map(|signal| 128 + signal);
                    return Ok(status.exit_status().or(signal).unwrap_or(1));
                }
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Waits until the game server ends. The result is its exit code.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    #[cfg(windows)]
    pub fn wait(self) -> io::Result<i32> {
        self.process.wait()
    }
}

/// The console input of the game server.
#[derive(Debug, Clone)]
pub struct Console {
    input: Arc<Mutex<PipeWriter>>,
    encoding: ConsoleEncoding,
    stop_command: String,
    time_limit: Duration,
}

impl Console {
    /// Sends all commands of the daemon to the game server. It ends when the daemon ends its input.
    pub fn copy_from(&self, mut daemon: impl BufRead) {
        let mut command = Vec::new();
        // Only complete lines have complete characters. Thus, the launcher can change their encoding.
        // An incomplete last line would also change the stop command that follows it.
        while daemon.read_until(b'\n', &mut command).is_ok() && command.ends_with(b"\n") {
            // An error shows that the game server closed its console. The daemon sees its end.
            let _ = self.write(&command);
            command.clear();
        }
    }

    /// Sends the stop command, and waits for the time that the game server has to save the world.
    ///
    /// When this function ends, the time limit is over. Then stop the launcher.
    pub fn stop_server(&self) {
        let _ = self.write(self.stop_command.as_bytes());
        std::thread::sleep(self.time_limit);
    }

    fn write(&self, command: &[u8]) -> io::Result<()> {
        let command = encode(command, self.encoding);
        let mut input = self.input.lock().unwrap_or_else(PoisonError::into_inner);
        input.write_all(&command)?;
        input.flush()
    }
}

/// Changes a UTF-8 command to the encoding of the game server.
fn encode(command: &[u8], encoding: ConsoleEncoding) -> Cow<'_, [u8]> {
    match encoding {
        ConsoleEncoding::Utf8 => command.into(),
        ConsoleEncoding::Utf16 => String::from_utf8_lossy(command)
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::{isolation::is_in_use, server_directory::ServerDirectory};

    fn console(encoding: ConsoleEncoding) -> (Console, io::PipeReader) {
        let (reader, writer) = io::pipe().unwrap();
        let console = Console {
            input: Arc::new(Mutex::new(writer)),
            encoding,
            stop_command: "stop\n".to_owned(),
            time_limit: Duration::ZERO,
        };
        (console, reader)
    }

    #[test]
    fn sends_the_stop_command_after_the_last_command() {
        let (console, mut reader) = console(ConsoleEncoding::Utf8);
        console.copy_from("say olá\nlist\nsay incompl".as_bytes());
        console.stop_server();
        drop(console);
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "say olá\nlist\nstop\n");
    }

    #[test]
    fn sends_all_commands_in_the_encoding_of_the_server() {
        let (console, mut reader) = console(ConsoleEncoding::Utf16);
        // Each read gives one byte. Thus, the parts of `á` do not arrive together.
        let daemon = io::BufReader::with_capacity(1, "say olá\n".as_bytes());
        console.copy_from(daemon);
        console.stop_server();
        drop(console);
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len() % 2, 0);
        let (units, _) = bytes.as_chunks::<2>();
        let units: Vec<_> = units.iter().copied().map(u16::from_le_bytes).collect();
        assert_eq!(String::from_utf16(&units).unwrap(), "say olá\nstop\n");
    }

    #[test]
    fn a_closed_console_does_not_stop_the_launcher() {
        let (console, reader) = console(ConsoleEncoding::Utf8);
        drop(reader);
        console.copy_from(&b"say hello\n"[..]);
        console.stop_server();
    }

    #[test]
    fn only_one_launcher_uses_a_server_directory() {
        let root = tempfile::tempdir().unwrap();
        let directory = ServerDirectory::open(root.path()).unwrap();
        assert!(!is_in_use(&directory).unwrap());
        let first = lock(root.path()).unwrap();
        assert!(is_in_use(&directory).unwrap());
        assert!(matches!(lock(root.path()), Err(TryLockError::WouldBlock)));
        drop(first);
        // The file stays, but only the lock is important.
        assert!(!is_in_use(&directory).unwrap());
        assert!(lock(root.path()).is_ok());
    }

    #[test]
    fn rejects_an_incorrect_task() {
        for input in ["", "\n", "{}\n", "exit\n"] {
            assert!(Task::read(input.as_bytes()).is_err());
        }
    }
}
