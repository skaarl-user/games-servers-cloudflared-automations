//! The isolation on Windows: an `AppContainer`, a job object, and a hidden desktop for each game server.
//!
//! An `AppContainer` can reach only the objects that permit its identity or all apps.
//! The desktop of the user permits all apps. Thus, the job and the hidden desktop protect it.

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gsm_core::{config::ServerName, game::Outgoing};
use tokio::task::JoinHandle;

use super::{Launch, MemoryLimit, Software, StartError, failed};
use crate::{
    formats,
    relay::Relay,
    system::{self, Desktop, Isolated, Job, Kind, Program, Sid, VirtualDrive, rights},
    unique,
};

/// The computer name that a game server gets. A Terraria server sends this name to each person who connects.
const COMPUTER: &str = "game-server";

/// The variables that contain no data of the user. Programs and libraries of Windows need them.
const SYSTEM_VARIABLES: [&str; 14] = [
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "CommonProgramW6432",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "SystemDrive",
    "SystemRoot",
    "windir",
];

/// The name of the `AppContainer` of a game server. Windows permits a maximum of 64 characters.
fn container_name(server: &ServerName) -> String {
    format!("gsm.server.{}", server.as_str())
}

/// Gives a new and empty directory the correct rights for a game server.
pub(super) fn protect_server_directory(path: &Path, server: &ServerName) -> io::Result<()> {
    let user = Sid::of_user()?.to_string();
    let server = Sid::of_container(&container_name(server))?.to_string();
    rights::replace(path, &formats::server_directory(&user, &server))
}

/// Deletes the data that Windows keeps for the identity of a game server.
pub(super) fn remove_identity(server: &ServerName) -> io::Result<()> {
    system::remove_container(&container_name(server))
}

/// The prepared isolation of one game server.
#[derive(Debug)]
pub(super) struct Isolation {
    identity: Sid,
    relay: Relay,
    relay_name: PathBuf,
    /// The path that the game server uses for its directory.
    directory: PathBuf,
    drive: Option<VirtualDrive>,
}

impl Isolation {
    pub(super) fn prepare(software: &Software, launch: &Launch) -> Result<Self, StartError> {
        let installed = launch.program.is_absolute().then_some(&launch.program);
        for path in [&software.launcher]
            .into_iter()
            .chain(installed)
            .chain(&launch.readable)
        {
            let rights = rights::read(path).map_err(failed("read the rights of a program"))?;
            if !formats::permits_all_apps(&rights) {
                return Err(StartError::NotAvailable(format!(
                    "Windows does not permit an isolated program to read {}. \
                     Install this program for all users in `Program Files`",
                    path.display()
                )));
            }
        }
        let identity = Sid::of_container(&container_name(&launch.name)).map_err(|error| {
            StartError::NotAvailable(format!("Windows cannot make an AppContainer: {error}"))
        })?;
        let rights = rights::read(&launch.directory)
            .map_err(failed("read the rights of the server directory"))?;
        if !formats::permits(&rights, &identity.to_string()) {
            return Err(StartError::Incorrect(format!(
                "the directory {} does not permit this game server",
                launch.directory.display()
            )));
        }
        let relay_name = PathBuf::from(format!(r"\\.\pipe\gsm-relay-{}", unique::name()));
        let relay = Relay::new(&relay_name, Some(&identity))
            .map_err(failed("make the relay of the game server"))?;
        // If the start fails later, the letter can stay. The next start of this game server then uses it again.
        let drive = launch
            .virtual_drive
            .then(|| VirtualDrive::new(&launch.directory))
            .transpose()
            .map_err(failed("make the virtual drive of the game server"))?;
        Ok(Self {
            relay,
            relay_name,
            identity,
            directory: drive
                .as_ref()
                .map_or_else(|| launch.directory.clone(), VirtualDrive::root),
            drive,
        })
    }

    pub(super) fn relay_name(&self) -> PathBuf {
        self.relay_name.clone()
    }

    pub(super) fn server_directory(&self) -> PathBuf {
        self.directory.clone()
    }

    #[expect(clippy::unused_self, reason = "the same function on Linux needs it")]
    pub(super) fn memory_limit(&self) -> MemoryLimit {
        MemoryLimit::Active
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
        let job = Job::new(launch.memory).map_err(failed("limit the game server"))?;
        let desktop = Sid::of_user()
            .and_then(|user| Desktop::new(&user, &self.identity))
            .map_err(failed("make a hidden desktop"))?;
        let process = Program {
            path: &software.launcher,
            arguments: &[],
            directory: &self.directory,
            input: input.into(),
            output: output.into(),
            kind: Kind::Launcher(Isolated {
                identity: &self.identity,
                internet: launch.outgoing == Outgoing::Https,
                job: &job,
                desktop: &desktop,
                environment: &environment(&self.directory, |name| std::env::var(name).ok()),
            }),
        }
        .start()
        .map_err(failed("start the isolation"))?;
        Ok(Process {
            inner: Arc::new(Running {
                process,
                job,
                drive: self.drive.clone(),
                _desktop: desktop,
            }),
            end: None,
            code: None,
        })
    }
}

/// The environment of the game server. All directories of the user become the directory of the server.
fn environment(
    server_directory: &Path,
    system: impl Fn(&str) -> Option<String>,
) -> Vec<(&'static str, String)> {
    let directory = server_directory.display().to_string();
    let root = system("SystemRoot").unwrap_or_else(|| r"C:\Windows".to_owned());
    let directories = ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "USERPROFILE"];
    // Windows gives the second value to programs that ask for the name of the computer.
    // Microsoft made this variable for the programs in a server cluster.
    let names = ["COMPUTERNAME", "_CLUSTER_NETWORK_NAME_"];
    SYSTEM_VARIABLES
        .into_iter()
        .filter_map(|name| system(name).map(|value| (name, value)))
        .chain([("PATH", format!(r"{root}\System32;{root}"))])
        .chain(directories.map(|name| (name, directory.clone())))
        .chain(names.map(|name| (name, COMPUTER.to_owned())))
        .collect()
}

/// The objects of a game server that operates.
#[derive(Debug)]
struct Running {
    process: system::Process,
    job: Job,
    drive: Option<VirtualDrive>,
    /// The game server connects to its desktop only when it loads the library for windows.
    _desktop: Desktop,
}

/// The process that contains the game server.
///
/// If the daemon drops this value, the game server continues until the console ends.
#[derive(Debug)]
pub struct Process {
    inner: Arc<Running>,
    /// A thread that waits for the end.
    end: Option<JoinHandle<io::Result<i32>>>,
    code: Option<i32>,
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
        if let Some(code) = self.code {
            return Ok(code);
        }
        let end = self.end.get_or_insert_with(|| {
            let inner = Arc::clone(&self.inner);
            tokio::task::spawn_blocking(move || {
                let code = inner.process.wait()?;
                // The launcher ended. It is possible that the game server ignored the stop command.
                inner.job.stop()?;
                if let Some(drive) = &inner.drive {
                    drive.remove()?;
                }
                Ok(code)
            })
        });
        let result = end.await;
        self.end = None;
        let code = result.map_err(io::Error::other).flatten()?;
        self.code = Some(code);
        Ok(code)
    }

    /// Stops the game server immediately. It cannot save the world.
    ///
    /// Use this function only if the game server does not obey the stop command and the user agrees.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system.
    pub fn stop_by_force(&mut self) -> io::Result<()> {
        self.inner.job.stop()
    }
}
