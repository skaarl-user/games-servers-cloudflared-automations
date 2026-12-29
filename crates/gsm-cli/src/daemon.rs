//! The connection to the daemon.

use std::{
    collections::VecDeque,
    env, io,
    path::PathBuf,
    time::{Duration, Instant},
};

use gsm_core::message::{Command, DaemonMessage, Event, Reply, Request, decode, encode};
use gsm_os::{
    background,
    local::{Address, Connection, Receiver, Sender},
};
use tokio::time::{sleep, timeout};

/// The program of the daemon. It is in the directory of this program.
const PROGRAM: &str = if cfg!(windows) { "gsmd.exe" } else { "gsmd" };
/// The time limit for the start and for the first answer of the daemon.
const START_LIMIT: Duration = Duration::from_secs(20);
/// The time between two starts of the daemon.
const RESTART_INTERVAL: Duration = Duration::from_secs(2);
/// The time between two attempts to connect.
const RETRY_INTERVAL: Duration = Duration::from_millis(50);
const CLOSED: &str = "the daemon closed the connection. Its log tells the cause";

/// A connection to the daemon that operates.
#[derive(Debug)]
pub(crate) struct Daemon {
    sender: Sender,
    receiver: Receiver,
    last_id: u32,
    /// The events that arrived before the answer to a request.
    events: VecDeque<Event>,
    /// The version of the software that the daemon has.
    pub(crate) version: String,
}

impl Daemon {
    /// Connects to the daemon. Starts it if it does not operate.
    pub(crate) async fn start() -> Result<Self, String> {
        let begin = Instant::now();
        let mut last_start: Option<Instant> = None;
        loop {
            // The daemon can end between the connection and the first answer. Then a new one is necessary.
            if let Some(daemon) = Self::find().await? {
                return Ok(daemon);
            }
            if begin.elapsed() > START_LIMIT {
                return Err(format!(
                    "the daemon did not start. To see the cause, start `{}` in this terminal",
                    program()?.display()
                ));
            }
            // A new daemon ends immediately if the old one did not end fully at this time. Thus, start it again.
            // Two daemons cannot operate at the same time.
            if last_start.is_none_or(|start| start.elapsed() > RESTART_INTERVAL) {
                let program = program()?;
                background::start(&program).map_err(|error| {
                    format!(
                        "the program cannot start the daemon `{}`: {error}",
                        program.display()
                    )
                })?;
                last_start = Some(Instant::now());
            }
            sleep(RETRY_INTERVAL).await;
        }
    }

    /// Connects to the daemon. The result is `None` if no daemon operates.
    pub(crate) async fn find() -> Result<Option<Self>, String> {
        let failed =
            |error: io::Error| format!("the program cannot connect to the daemon: {error}");
        let address = Address::of_user(|name| env::var_os(name)).map_err(failed)?;
        let Connection { sender, receiver } = match Connection::connect(&address).await {
            Ok(connection) => connection,
            Err(error) if is_absent(&error) => return Ok(None),
            Err(error) => return Err(failed(error)),
        };
        let mut daemon = Self {
            sender,
            receiver,
            last_id: 0,
            events: VecDeque::new(),
            version: String::new(),
        };
        let answer = timeout(START_LIMIT, daemon.ask(Command::ShowDaemon)).await;
        match answer.map_err(|_| "the daemon does not answer".to_owned())?? {
            Some(Reply::Daemon { version }) => {
                daemon.version = version;
                Ok(Some(daemon))
            }
            Some(_) => Err(UNEXPECTED.to_owned()),
            None => Ok(None),
        }
    }

    /// Sends a command, and waits for the answer.
    pub(crate) async fn request(&mut self, command: Command) -> Result<Reply, String> {
        self.ask(command).await?.ok_or_else(|| CLOSED.to_owned())
    }

    /// Sends a command that has no data in its answer.
    pub(crate) async fn order(&mut self, command: Command) -> Result<(), String> {
        match self.request(command).await? {
            Reply::Accepted => Ok(()),
            _ => Err(UNEXPECTED.to_owned()),
        }
    }

    /// Waits for the next event. The caller can stop this function at each time.
    pub(crate) async fn event(&mut self) -> Result<Event, String> {
        self.next_event().await?.ok_or_else(|| CLOSED.to_owned())
    }

    /// Waits for the next event. The result is `None` if the daemon closed the connection.
    pub(crate) async fn next_event(&mut self) -> Result<Option<Event>, String> {
        if let Some(event) = self.events.pop_front() {
            return Ok(Some(event));
        }
        loop {
            match self.receive().await? {
                Some(DaemonMessage::Event(event)) => return Ok(Some(event)),
                // The answer to a request that the caller stopped.
                Some(DaemonMessage::Reply { .. } | DaemonMessage::Refusal { .. }) => {}
                None => return Ok(None),
            }
        }
    }

    /// The events that arrived before the last answer.
    pub(crate) fn old_events(&mut self) -> VecDeque<Event> {
        std::mem::take(&mut self.events)
    }

    /// Sends a command, and waits for the answer. The result is `None` if the daemon closed the connection.
    async fn ask(&mut self, command: Command) -> Result<Option<Reply>, String> {
        self.last_id = self.last_id.wrapping_add(1);
        let id = self.last_id;
        let bytes = encode(&Request { id, command }).map_err(|error| error.to_string())?;
        if let Err(error) = self.sender.send(&bytes).await {
            return if is_closed(&error) {
                Ok(None)
            } else {
                Err(format!("the program cannot send a command: {error}"))
            };
        }
        loop {
            match self.receive().await? {
                Some(DaemonMessage::Reply { id: answer, reply }) if answer == id => {
                    return Ok(Some(reply));
                }
                Some(DaemonMessage::Refusal {
                    id: answer,
                    message,
                }) if answer == id => return Err(message),
                Some(DaemonMessage::Event(event)) => self.events.push_back(event),
                Some(DaemonMessage::Reply { .. } | DaemonMessage::Refusal { .. }) => {}
                None => return Ok(None),
            }
        }
    }

    async fn receive(&mut self) -> Result<Option<DaemonMessage>, String> {
        match self.receiver.receive().await {
            Ok(Some(bytes)) => decode(&bytes).map(Some).map_err(|error| error.to_string()),
            Ok(None) => Ok(None),
            Err(error) if is_closed(&error) => Ok(None),
            Err(error) => Err(format!("the connection to the daemon failed: {error}")),
        }
    }
}

/// The answer does not agree with the command. This is a defect of the software.
pub(crate) const UNEXPECTED: &str = "the daemon sent an incorrect answer";

fn program() -> Result<PathBuf, String> {
    env::current_exe()
        .map(|program| program.with_file_name(PROGRAM))
        .map_err(|error| format!("the program cannot find its directory: {error}"))
}

fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

fn is_closed(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof
    )
}
