//! The start and the operation of one game server.

use std::{
    collections::BTreeMap,
    io::{self, PipeWriter, Write},
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc as blocking_mpsc,
    },
    time::Duration,
};

use gsm_core::{
    config::Access,
    game::{AccessControl, Program, Runtime, StartInput},
    server::Event,
    text::ConsoleLine,
};
use gsm_games::InstalledFiles;
use gsm_os::{
    isolation::{self, GameServer, Launch, MemoryLimit, Process, Software, Stop},
    relay::{Limits, Relay},
};
use tokio::{net::TcpListener, sync::Notify, time::interval};

use crate::{
    daemon_log,
    manager::Input,
    output,
    work::{PLATFORM, Work, blocking},
};

/// The maximum number of console commands that wait for the server.
const CONSOLE_QUEUE: usize = 256;
/// The time between two checks if the server is ready.
const READY_INTERVAL: Duration = Duration::from_millis(500);
/// The time to read the last output after the end of the server.
const OUTPUT_LIMIT: Duration = Duration::from_secs(5);

/// Controls a game server. The daemon can use it before the process exists.
///
/// If the daemon drops this value, the launcher stops the game server.
#[derive(Debug)]
pub(crate) struct Controls {
    console: blocking_mpsc::SyncSender<ConsoleLine>,
    signals: Arc<Signals>,
}

#[derive(Debug, Default)]
struct Signals {
    is_cancelled: AtomicBool,
    stop_by_force: Notify,
}

/// The other side of [`Controls`].
#[derive(Debug)]
pub(crate) struct Commands {
    console: blocking_mpsc::Receiver<ConsoleLine>,
    signals: Arc<Signals>,
}

impl Controls {
    pub(crate) fn new() -> (Self, Commands) {
        let (sender, receiver) = blocking_mpsc::sync_channel(CONSOLE_QUEUE);
        let signals = Arc::new(Signals::default());
        let controls = Self {
            console: sender,
            signals: Arc::clone(&signals),
        };
        let commands = Commands {
            console: receiver,
            signals,
        };
        (controls, commands)
    }

    /// Sends a command to the console. A command before the start of the process waits for the process.
    pub(crate) fn send(&self, line: ConsoleLine) -> Result<(), String> {
        self.console
            .try_send(line)
            .map_err(|_| "the game server does not read its console at this time".to_owned())
    }

    /// Prevents the start of the process, if it does not exist at this time.
    pub(crate) fn cancel(&self) {
        self.signals.is_cancelled.store(true, Ordering::Relaxed);
    }

    /// Stops all processes of the game server immediately.
    pub(crate) fn stop_by_force(&self) {
        self.signals.stop_by_force.notify_one();
    }
}

/// All data for the start of the process.
struct Prepared {
    launch: Launch,
    /// The port for the players.
    players: TcpListener,
}

/// Starts a game server, and waits until it ends. The result is the last event of the server.
pub(crate) async fn run(
    work: Work,
    launcher: PathBuf,
    address: gsm_os::local::Address,
    commands: Commands,
) -> Event {
    let started = async {
        let prepared = prepare(&work).await?;
        if commands.signals.is_cancelled.load(Ordering::Relaxed) {
            return Err("the user stopped the start".to_owned());
        }
        let software = Software {
            launcher,
            private_directory: work.directories.state().to_owned(),
            local_protocol: address,
        };
        let server = isolation::start(&software, &prepared.launch)
            .await
            .map_err(|error| error.to_string())?;
        Ok((server, prepared.players))
    };
    match started.await {
        Ok((server, players)) => operate(&work, server, players, commands).await,
        Err(message) => Event::NotStarted { message },
    }
}

/// Examines the server files, writes the configuration of the server, and opens the port for the players.
async fn prepare(work: &Work) -> Result<Prepared, String> {
    let blocking_work = work.clone();
    let launch = blocking(move || launch(&blocking_work)).await?;
    // The software opens the port now. Thus, the user sees a problem before the game server starts.
    let port = work.config.port.get();
    let address = match work.config.access {
        Access::ThisComputer => Ipv4Addr::LOCALHOST,
        Access::LocalNetwork => Ipv4Addr::UNSPECIFIED,
    };
    let players = TcpListener::bind(SocketAddr::from((address, port)))
        .await
        .map_err(|error| {
            if error.kind() == io::ErrorKind::AddrInUse {
                format!(
                    "a different program uses the port {port}. Stop this program, \
                     or select a different port with the setting `servers.{}.port`",
                    work.name.as_str()
                )
            } else {
                format!("the software cannot open the port {port} for the players: {error}")
            }
        })?;
    Ok(Prepared { launch, players })
}

fn launch(work: &Work) -> Result<Launch, String> {
    let directory = work.directory()?;
    let installed = work.installed.as_ref();
    let installed = installed.ok_or("the server is not installed")?;
    installed
        .verify(&directory)
        .map_err(|error| error.to_string())?;
    let dependency = find_dependency(work, installed)?;

    let records = work.records();
    let read = |error: io::Error| format!("the software cannot read its private files: {error}");
    let accepted = records.agreement().map_err(read)?;
    let agreement = work.game.agreement.as_ref();
    let port = free_port().map_err(|error| format!("there is no free port: {error}"))?;
    let ports: BTreeMap<_, _> = [(work.game.player_port().id.clone(), port)].into();
    let password = (work.game.access == AccessControl::Password)
        .then(|| records.password().map_err(read))
        .transpose()?;
    let plan = work
        .game
        .plan_start(&StartInput {
            platform: PLATFORM,
            version: installed.version(),
            memory: work.config.memory_mib,
            settings: &work.config.settings,
            ports: &ports,
            password: password.as_ref(),
            agreement_accepted: agreement.map(|agreement| &agreement.url) == accepted.as_ref(),
        })
        .map_err(|error| error.to_string())?;
    for (path, contents) in &plan.files {
        let path = Path::new(path.as_str());
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or(Ok(()), |parent| directory.create_directory(parent))
            .and_then(|()| directory.write(path, contents.expose().as_bytes()))
            .map_err(|error| format!("the software cannot write `{}`: {error}", path.display()))?;
    }
    let program = match plan.program {
        Program::File(path) => path.as_str().into(),
        Program::Java => dependency.ok_or("the server needs Java, but its record is incorrect")?,
    };
    Ok(Launch {
        name: work.name.clone(),
        directory: work.directories.server(&work.name),
        virtual_drive: plan.runtime == Runtime::Java,
        program,
        arguments: plan.args,
        readable: Vec::new(),
        port,
        outgoing: plan.outgoing,
        memory: plan.memory_limit,
        console_encoding: plan.console_encoding,
        stop: Stop {
            command: work.game.stop.console.clone(),
            time_limit: work.game.stop.timeout,
        },
    })
}

/// The path of the program of a different vendor that the server needs.
fn find_dependency(work: &Work, installed: &InstalledFiles) -> Result<Option<PathBuf>, String> {
    let Some(dependency) = installed.dependency() else {
        return Ok(None);
    };
    match work.computer.find(dependency) {
        Ok(Some(path)) => Ok(Some(path)),
        Ok(None) => Err(format!(
            "the server needs {dependency}, but it is not installed on this computer. Install it first"
        )),
        Err(error) => Err(error.to_string()),
    }
}

/// Finds a port that no program uses now. The game server listens on it in its isolation.
fn free_port() -> io::Result<u16> {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
}

/// Carries the console, the output, and the players of a server until it ends.
async fn operate(
    work: &Work,
    server: GameServer,
    players: TcpListener,
    commands: Commands,
) -> Event {
    let GameServer {
        console,
        output,
        relay,
        process,
        memory_limit,
    } = server;
    let name = &work.name;
    if memory_limit == MemoryLimit::NotAvailable {
        let message = "this system does not supply `systemd`. Thus, the server has no memory limit";
        send(
            work,
            Input::Notice {
                server: name.clone(),
                message: message.to_owned(),
            },
        )
        .await;
    }
    let Commands {
        console: lines,
        signals,
    } = commands;
    std::thread::spawn(move || write_console(console, &lines));
    let (server, inputs) = (name.clone(), work.inputs.clone());
    let output = tokio::spawn(output::read(output, async move |lines| {
        let server = server.clone();
        // An error shows that the daemon stops.
        let _ = inputs.send(Input::Lines { server, lines }).await;
    }));
    let code = tokio::select! {
        code = wait(process, &signals.stop_by_force) => code,
        () = serve(work, &relay, players) => None,
    };
    // The clients must see the last lines before they see the end of the server.
    let _ = tokio::time::timeout(OUTPUT_LIMIT, output).await;
    Event::Exited { code }
}

async fn send(work: &Work, input: Input) {
    // An error shows that the daemon stops.
    let _ = work.inputs.send(input).await;
}

/// Waits for the end of the process. The result is its exit code.
async fn wait(mut process: Process, stop_by_force: &Notify) -> Option<i32> {
    loop {
        tokio::select! {
            result = process.wait() => {
                return result
                    .inspect_err(|error| {
                        daemon_log::error(&format!("the end of a game server is not known: {error}"));
                    })
                    .ok();
            }
            () = stop_by_force.notified() => {
                if let Err(error) = process.stop_by_force() {
                    daemon_log::error(&format!("the stop by force failed: {error}"));
                }
            }
        }
    }
}

/// Waits until the server is ready, and then carries the traffic of the players. This function never ends.
async fn serve(work: &Work, relay: &Relay, players: TcpListener) {
    let mut check = interval(READY_INTERVAL);
    loop {
        tokio::select! {
            _ = check.tick() => {
                if relay.is_ready().await {
                    break;
                }
            }
            // A player who is too early gets a closed connection immediately.
            _ = players.accept() => {}
        }
    }
    let server = work.name.clone();
    let event = Event::Ready;
    send(work, Input::Server { server, event }).await;
    relay.serve(players, Limits::default()).await;
}

/// Writes the commands to the console until the server or the daemon ends.
fn write_console(mut console: PipeWriter, lines: &blocking_mpsc::Receiver<ConsoleLine>) {
    for line in lines {
        let line = format!("{}\n", line.as_str());
        if console.write_all(line.as_bytes()).is_err() {
            // The server closed its console. The daemon sees its end.
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_before_the_start_waits_for_the_process() {
        let (controls, commands) = Controls::new();
        let line = |text: &str| text.parse::<ConsoleLine>().unwrap();
        controls.send(line("say hello")).unwrap();
        controls.send(line("stop")).unwrap();
        controls.cancel();
        assert!(commands.signals.is_cancelled.load(Ordering::Relaxed));
        drop(controls);
        let (mut reader, writer) = io::pipe().unwrap();
        write_console(writer, &commands.console);
        let mut text = String::new();
        io::Read::read_to_string(&mut reader, &mut text).unwrap();
        assert_eq!(text, "say hello\nstop\n");
    }

    #[test]
    fn a_console_that_nobody_reads_gives_an_error() {
        let (controls, _commands) = Controls::new();
        let line: ConsoleLine = "say hello".parse().unwrap();
        for _ in 0..CONSOLE_QUEUE {
            controls.send(line.clone()).unwrap();
        }
        assert!(controls.send(line).is_err());
    }
}
