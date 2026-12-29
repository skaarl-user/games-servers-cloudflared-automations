//! The states of a game server, and the function [`step`] that controls them.
//!
//! The daemon sends each [`Event`] to [`step`]. Then it does the actions in their order.
//! It sends the result of an action as a new event.
//!
//! The state contains its own time limit. The daemon waits until [`ServerState::deadline`],
//! and then it sends [`Event::TimePassed`]. An early or a late event of this type is not a problem.
//!
//! When the computer stops, the daemon sends [`Request::Stop`] for each server that operates.
//! It then ignores [`Action::AskToStopByForce`], because there is no time for a question.

use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{
    game::{GameDefinition, Version},
    text::ConsoleLine,
};

/// The maximum number of automatic starts in [`AUTOMATIC_START_WINDOW`].
pub const MAX_AUTOMATIC_STARTS: usize = 3;
/// The time in which [`MAX_AUTOMATIC_STARTS`] applies.
pub const AUTOMATIC_START_WINDOW: Duration = Duration::from_mins(10);
/// The time between a failure and the automatic start. The user can stop the start in this time.
pub const AUTOMATIC_START_DELAY: Duration = Duration::from_secs(10);

/// The state of one game server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    phase: Phase,
    automatic_starts: Vec<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Absent,
    Installing,
    Stopped,
    Starting {
        deadline: Instant,
    },
    Operating,
    Stopping {
        /// `None` after the software asked the user.
        deadline: Option<Instant>,
        /// The failure that caused the stop. `None` if the user stopped the server.
        failure: Option<Failure>,
    },
    Failed {
        failure: Failure,
        automatic_start: Option<Instant>,
    },
    Updating,
    BackingUp,
    Restoring,
    Removing,
}

/// The state of a game server, as the clients see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Status {
    /// The server files are not installed.
    Absent,
    /// The software installs the server files.
    Installing,
    /// The server is ready for a start.
    Stopped,
    /// The server started, but it does not accept players at this time.
    Starting,
    /// The server accepts players.
    Operating,
    /// The server saves the world and stops.
    Stopping {
        /// The time limit ended. The user decides if the software stops the server by force.
        overdue: bool,
    },
    /// The server stopped because of a problem.
    Failed {
        /// The problem.
        failure: Failure,
        /// The software starts the server again automatically in a short time.
        starts_again: bool,
    },
    /// The software makes a backup and replaces the server files.
    Updating,
    /// The software copies the worlds into a backup.
    BackingUp,
    /// The software replaces the worlds with the worlds of a backup.
    Restoring,
    /// The software removes the server and its worlds.
    Removing,
}

/// The problem that stopped a game server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Failure {
    /// The daemon could not start the server.
    NotStarted {
        /// The cause.
        message: String,
    },
    /// The server did not become ready in its time limit.
    StartTimeLimit,
    /// The server stopped, but the user did not stop it.
    UnexpectedExit {
        /// The exit code, if the operating system supplies one.
        code: Option<i32>,
    },
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted { message } => {
                write!(formatter, "the server did not start: {message}")
            }
            Self::StartTimeLimit => formatter.write_str(
                "the server was not ready in its time limit. Read the log of the server",
            ),
            Self::UnexpectedExit { code: Some(code) } => write!(
                formatter,
                "the server stopped unexpectedly with the code {code}. Read the log of the server"
            ),
            Self::UnexpectedExit { code: None } => {
                formatter.write_str("the server stopped unexpectedly. Read the log of the server")
            }
        }
    }
}

/// An event that can change the state of a game server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The user asks for something.
    Request(Request),
    /// The installation, the update, the backup, the restoration, or the removal is complete.
    Completed,
    /// The installation, the update, the backup, the restoration, or the removal stopped with a problem.
    ///
    /// After an update, this event tells that the old server files are in use again.
    NotCompleted {
        /// The cause.
        message: String,
    },
    /// The server listens on its port.
    Ready,
    /// The daemon could not start the server. No process of the server exists.
    NotStarted {
        /// The cause.
        message: String,
    },
    /// The process of the server ended.
    Exited {
        /// The exit code, if the operating system supplies one.
        code: Option<i32>,
    },
    /// The time is later. The daemon sends this event at [`ServerState::deadline`].
    TimePassed,
}

/// The server files that the user wants.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    /// The version. `None` is the newest version.
    pub version: Option<Version>,
    /// The user read the warning about [`AccessControl::UncheckedAllowlist`](crate::game::AccessControl).
    ///
    /// Without this permission, the software does not install a version that cannot examine the accounts of the players.
    pub accepts_unchecked_players: bool,
}

/// A request of the user for one game server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Install the server files.
    Install(Selection),
    /// Start the server.
    Start,
    /// Save the world and stop the server. This also stops an automatic start.
    Stop,
    /// Stop the server without a save. It is permitted only after the time limit of a stop.
    StopByForce,
    /// Update the server files. This also corrects changed files.
    Update(Selection),
    /// Copy the worlds into a backup.
    BackUp,
    /// Replace the worlds with the worlds of the backup with this number.
    Restore(u64),
    /// Remove the server and its worlds. The client must confirm this first.
    Remove,
    /// Send a command to the console.
    Console(ConsoleLine),
}

/// An action that the daemon must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Get and verify the server files. The result is `Completed` or `NotCompleted`.
    InstallServerFiles(Selection),
    /// Start the server in the isolation.
    ///
    /// The results are `Ready`, and then `Exited`. If no process of the server exists, the result is `NotStarted`.
    /// If the user stops the server before its process exists, cancel the start and send `NotStarted`.
    StartServer,
    /// Start the add-ons of this server.
    StartAddOns,
    /// Stop the add-ons of this server, and remove their router rules.
    StopAddOns,
    /// Send a command to the console of the server.
    SendToConsole(ConsoleLine),
    /// Ask the user if the software must stop the server by force.
    AskToStopByForce,
    /// Stop all processes of the server immediately. The result is `Exited`.
    StopByForce,
    /// Copy the worlds into a backup, and then replace the server files. If the backup fails, keep the old files.
    /// The result is `Completed` or `NotCompleted`.
    UpdateServerFiles(Selection),
    /// Copy the worlds into a backup. The result is `Completed` or `NotCompleted`.
    BackUpWorlds,
    /// Replace the worlds with the worlds of the backup with this number. The result is `Completed` or `NotCompleted`.
    RestoreWorlds(u64),
    /// Remove the server and its worlds. The result is `Completed` or `NotCompleted`.
    RemoveServer,
    /// Tell the user about a problem that is not a part of the new state.
    ReportProblem(String),
}

/// The current state does not permit the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotPermitted {
    /// The request.
    pub request: Request,
    /// The current state.
    pub status: Status,
}

impl fmt::Display for NotPermitted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let request = match self.request {
            Request::Install(_) => "install the server",
            Request::Start => "start the server",
            Request::Stop => "stop the server",
            Request::StopByForce => "stop the server by force",
            Request::Update(_) => "update the server",
            Request::BackUp => "make a backup",
            Request::Restore(_) => "restore a backup",
            Request::Remove => "remove the server",
            Request::Console(_) => "send a console command",
        };
        let status = match self.status {
            Status::Absent => "is not installed. Install it first",
            Status::Installing => "is not fully installed. Wait for the installation",
            Status::Stopped => "is installed and stopped",
            Status::Starting => "starts at this time. Wait, or stop it first",
            Status::Operating => "operates. Stop it first",
            Status::Stopping { overdue: false } => "saves the world and stops. Wait for the stop",
            Status::Stopping { overdue: true } => {
                "does not stop in its time limit. Wait, or stop it by force"
            }
            Status::Failed { .. } => "stopped because of a problem",
            Status::Updating => "is not fully updated. Wait for the update",
            Status::BackingUp => "is in use by a backup. Wait for the end of the backup",
            Status::Restoring => "is not fully restored. Wait for the end of the restoration",
            Status::Removing => "is not fully removed. Wait for the removal",
        };
        write!(
            formatter,
            "the software cannot {request} now. The server {status}"
        )
    }
}

impl Error for NotPermitted {}

impl ServerState {
    /// A server without server files.
    #[must_use]
    pub fn absent() -> Self {
        Phase::Absent.into()
    }

    /// A server with verified files that does not operate. A daemon starts with this state.
    #[must_use]
    pub fn stopped() -> Self {
        Phase::Stopped.into()
    }

    /// The state as the clients see it.
    #[must_use]
    pub fn status(&self) -> Status {
        match &self.phase {
            Phase::Absent => Status::Absent,
            Phase::Installing => Status::Installing,
            Phase::Stopped => Status::Stopped,
            Phase::Starting { .. } => Status::Starting,
            Phase::Operating => Status::Operating,
            Phase::Stopping { deadline, .. } => Status::Stopping {
                overdue: deadline.is_none(),
            },
            Phase::Failed {
                failure,
                automatic_start,
            } => Status::Failed {
                failure: failure.clone(),
                starts_again: automatic_start.is_some(),
            },
            Phase::Updating => Status::Updating,
            Phase::BackingUp => Status::BackingUp,
            Phase::Restoring => Status::Restoring,
            Phase::Removing => Status::Removing,
        }
    }

    /// The time at which the daemon must send [`Event::TimePassed`].
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Starting { deadline } => Some(deadline),
            Phase::Stopping { deadline, .. } => deadline,
            Phase::Failed {
                automatic_start, ..
            } => automatic_start,
            _ => None,
        }
    }

    /// Tells if the state has a deadline that is not in the future.
    fn is_due(&self, now: Instant) -> bool {
        self.deadline().is_some_and(|deadline| deadline <= now)
    }

    /// The automatic starts that count for the limit.
    fn recent_automatic_starts(&self, now: Instant) -> Vec<Instant> {
        let is_recent = |start: &&Instant| now.duration_since(**start) < AUTOMATIC_START_WINDOW;
        self.automatic_starts
            .iter()
            .filter(is_recent)
            .copied()
            .collect()
    }
}

impl From<Phase> for ServerState {
    fn from(phase: Phase) -> Self {
        Self {
            phase,
            automatic_starts: Vec::new(),
        }
    }
}

/// Finds the next state of a game server, and the actions that the daemon must do.
///
/// An event that does not apply to the state changes nothing. An example is a late [`Event::Ready`].
///
/// # Errors
///
/// Returns an error if the state does not permit a request of the user. The state then stays the same.
pub fn step(
    state: &ServerState,
    event: Event,
    game: &GameDefinition,
    now: Instant,
) -> Result<(ServerState, Vec<Action>), NotPermitted> {
    let mut automatic_starts = state.recent_automatic_starts(now);
    let (phase, actions) = match event {
        Event::Request(request) => answer(state, request, game, now)?,
        Event::TimePassed if state.is_due(now) => {
            if matches!(state.phase, Phase::Failed { .. }) {
                automatic_starts.push(now);
            }
            end_of_time(&state.phase, game, now)
        }
        event => {
            let starts_again = automatic_starts.len() < MAX_AUTOMATIC_STARTS;
            observe(&state.phase, event, starts_again, now)
        }
    };
    let state = ServerState {
        phase,
        automatic_starts,
    };
    Ok((state, actions))
}

/// Does a request of the user.
fn answer(
    state: &ServerState,
    request: Request,
    game: &GameDefinition,
    now: Instant,
) -> Result<(Phase, Vec<Action>), NotPermitted> {
    let phase = state.phase.clone();
    Ok(match (phase, request) {
        (Phase::Absent, Request::Install(selection)) => (
            Phase::Installing,
            vec![Action::InstallServerFiles(selection)],
        ),

        (Phase::Stopped | Phase::Failed { .. }, Request::Start) => start(game, now),

        // The user can type the stop command. If this were not a stop, the exit would look like a failure.
        (phase @ (Phase::Starting { .. } | Phase::Operating), Request::Console(line))
            if line.as_str().trim() != game.stop.console.as_str() =>
        {
            (phase, vec![Action::SendToConsole(line)])
        }
        (Phase::Starting { .. }, Request::Stop | Request::Console(_)) => stop(None, game, now),
        (Phase::Operating, Request::Stop | Request::Console(_)) => {
            let (phase, send_stop) = stop(None, game, now);
            // The add-on stops before the server stops (ADR 0007).
            (phase, [vec![Action::StopAddOns], send_stop].concat())
        }
        (phase @ Phase::Stopping { .. }, Request::Console(line)) => {
            (phase, vec![Action::SendToConsole(line)])
        }
        (phase @ Phase::Stopping { deadline: None, .. }, Request::StopByForce) => {
            (phase, vec![Action::StopByForce])
        }
        (
            Phase::Failed {
                failure,
                automatic_start: Some(_),
            },
            Request::Stop,
        ) => (failed(failure), vec![]),

        (Phase::Stopped | Phase::Failed { .. }, Request::Update(selection)) => {
            (Phase::Updating, vec![Action::UpdateServerFiles(selection)])
        }
        (Phase::Stopped | Phase::Failed { .. }, Request::BackUp) => {
            (Phase::BackingUp, vec![Action::BackUpWorlds])
        }
        (Phase::Stopped | Phase::Failed { .. }, Request::Restore(backup)) => {
            (Phase::Restoring, vec![Action::RestoreWorlds(backup)])
        }
        (Phase::Absent | Phase::Stopped | Phase::Failed { .. }, Request::Remove) => {
            (Phase::Removing, vec![Action::RemoveServer])
        }

        (_, request) => {
            let status = state.status();
            return Err(NotPermitted { request, status });
        }
    })
}

/// Finds the next phase after a report of the daemon.
fn observe(phase: &Phase, event: Event, starts_again: bool, now: Instant) -> (Phase, Vec<Action>) {
    match (phase, event) {
        (
            Phase::Installing | Phase::Updating | Phase::BackingUp | Phase::Restoring,
            Event::Completed,
        ) => (Phase::Stopped, vec![]),
        (
            Phase::Updating | Phase::BackingUp | Phase::Restoring,
            Event::NotCompleted { message },
        ) => (Phase::Stopped, vec![Action::ReportProblem(message)]),
        (Phase::Removing, Event::Completed) => (Phase::Absent, vec![]),
        // After a removal, some files are possibly missing. Only an installation or a removal is safe then.
        (Phase::Installing | Phase::Removing, Event::NotCompleted { message }) => {
            (Phase::Absent, vec![Action::ReportProblem(message)])
        }

        (Phase::Starting { .. }, Event::Ready) => (Phase::Operating, vec![Action::StartAddOns]),
        (Phase::Starting { .. }, Event::NotStarted { message }) => {
            (failed(Failure::NotStarted { message }), vec![])
        }
        (Phase::Starting { .. }, Event::Exited { code }) => {
            (failed(Failure::UnexpectedExit { code }), vec![])
        }
        (Phase::Operating, Event::Exited { code }) => {
            let phase = Phase::Failed {
                failure: Failure::UnexpectedExit { code },
                automatic_start: starts_again.then(|| now + AUTOMATIC_START_DELAY),
            };
            (phase, vec![Action::StopAddOns])
        }
        (Phase::Stopping { failure, .. }, Event::Exited { .. } | Event::NotStarted { .. }) => {
            (failure.clone().map_or(Phase::Stopped, failed), vec![])
        }

        (phase, _) => (phase.clone(), vec![]),
    }
}

/// Finds the next phase at the deadline of a phase.
fn end_of_time(phase: &Phase, game: &GameDefinition, now: Instant) -> (Phase, Vec<Action>) {
    match phase {
        Phase::Failed { .. } => start(game, now),
        // The process still exists. A second start would damage the world, so the server must stop first.
        Phase::Starting { .. } => stop(Some(Failure::StartTimeLimit), game, now),
        Phase::Stopping { failure, .. } => {
            let failure = failure.clone();
            let phase = Phase::Stopping {
                deadline: None,
                failure,
            };
            (phase, vec![Action::AskToStopByForce])
        }
        phase => (phase.clone(), vec![]),
    }
}

fn start(game: &GameDefinition, now: Instant) -> (Phase, Vec<Action>) {
    let deadline = now + game.ready.timeout;
    (Phase::Starting { deadline }, vec![Action::StartServer])
}

fn stop(failure: Option<Failure>, game: &GameDefinition, now: Instant) -> (Phase, Vec<Action>) {
    let phase = Phase::Stopping {
        deadline: Some(now + game.stop.timeout),
        failure,
    };
    (
        phase,
        vec![Action::SendToConsole(game.stop.console.clone())],
    )
}

fn failed(failure: Failure) -> Phase {
    Phase::Failed {
        failure,
        automatic_start: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn game() -> GameDefinition {
        toml::from_str(include_str!("../../gsm-games/games/terraria.toml")).unwrap()
    }

    /// A server with a clock.
    struct Server {
        state: ServerState,
        game: GameDefinition,
        now: Instant,
    }

    impl Server {
        fn new(state: ServerState) -> Self {
            Self {
                state,
                game: game(),
                now: Instant::now(),
            }
        }

        fn stopped() -> Self {
            Self::new(ServerState::stopped())
        }

        fn operating() -> Self {
            let mut server = Self::stopped();
            server.send(Event::Request(Request::Start));
            server.send(Event::Ready);
            assert_eq!(server.state.status(), Status::Operating);
            server
        }

        fn try_send(&mut self, event: Event) -> Result<Vec<Action>, NotPermitted> {
            let (state, actions) = step(&self.state, event, &self.game, self.now)?;
            self.state = state;
            Ok(actions)
        }

        fn send(&mut self, event: Event) -> Vec<Action> {
            self.try_send(event).unwrap()
        }

        /// Waits until the deadline of the state.
        fn wait(&mut self) -> Vec<Action> {
            self.now = self.state.deadline().unwrap();
            self.send(Event::TimePassed)
        }
    }

    fn console(line: &str) -> ConsoleLine {
        line.parse().unwrap()
    }

    fn second_before(time: Instant) -> Instant {
        time.checked_sub(SECOND).unwrap()
    }

    fn send_stop() -> Action {
        Action::SendToConsole(console("exit"))
    }

    fn failed(failure: Failure, starts_again: bool) -> Status {
        Status::Failed {
            failure,
            starts_again,
        }
    }

    const CRASH: Event = Event::Exited { code: Some(1) };
    const CRASHED: Failure = Failure::UnexpectedExit { code: Some(1) };

    #[test]
    fn installs_a_server() {
        let mut server = Server::new(ServerState::absent());
        let install = Event::Request(Request::Install(Selection::default()));
        assert_eq!(
            server.send(install.clone()),
            [Action::InstallServerFiles(Selection::default())]
        );
        let message = "no connection".to_owned();
        assert_eq!(
            server.send(Event::NotCompleted {
                message: message.clone()
            }),
            [Action::ReportProblem(message)]
        );
        assert_eq!(server.state.status(), Status::Absent);
        server.send(install);
        assert_eq!(server.state.status(), Status::Installing);
        assert_eq!(server.send(Event::Completed), []);
        assert_eq!(server.state, ServerState::stopped());
    }

    #[test]
    fn starts_and_stops_a_server_with_its_add_ons() {
        let mut server = Server::stopped();
        assert_eq!(
            server.send(Event::Request(Request::Start)),
            [Action::StartServer]
        );
        assert_eq!(server.state.status(), Status::Starting);
        assert_eq!(server.send(Event::Ready), [Action::StartAddOns]);
        assert_eq!(server.state.deadline(), None);
        assert_eq!(
            server.send(Event::Request(Request::Stop)),
            [Action::StopAddOns, send_stop()]
        );
        assert_eq!(server.state.status(), Status::Stopping { overdue: false });
        assert_eq!(server.send(Event::Exited { code: Some(0) }), []);
        assert_eq!(server.state.status(), Status::Stopped);
    }

    #[test]
    fn asks_the_user_before_a_stop_by_force() {
        let mut server = Server::operating();
        server.send(Event::Request(Request::Stop));
        assert!(
            server
                .try_send(Event::Request(Request::StopByForce))
                .is_err()
        );
        assert_eq!(server.wait(), [Action::AskToStopByForce]);
        assert_eq!(server.state.status(), Status::Stopping { overdue: true });
        // The software asks one time, and it does nothing without an answer.
        server.now += Duration::from_hours(1);
        assert_eq!(server.state.deadline(), None);
        assert_eq!(server.send(Event::TimePassed), []);
        assert_eq!(
            server.send(Event::Request(Request::StopByForce)),
            [Action::StopByForce]
        );
        assert_eq!(server.state.status(), Status::Stopping { overdue: true });
        server.send(Event::Exited { code: None });
        assert_eq!(server.state.status(), Status::Stopped);
    }

    #[test]
    fn a_server_that_is_not_ready_in_time_stops_before_it_is_failed() {
        let mut server = Server::stopped();
        server.send(Event::Request(Request::Start));
        assert_eq!(server.wait(), [send_stop()]);
        assert_eq!(server.state.status(), Status::Stopping { overdue: false });
        assert!(server.try_send(Event::Request(Request::Start)).is_err());
        assert_eq!(server.send(Event::Ready), []);
        server.send(Event::Exited { code: Some(0) });
        assert_eq!(
            server.state.status(),
            failed(Failure::StartTimeLimit, false)
        );
    }

    #[test]
    fn a_failed_start_does_not_start_again_automatically() {
        let message = "the isolation is not available".to_owned();
        for (event, failure) in [
            (
                Event::NotStarted {
                    message: message.clone(),
                },
                Failure::NotStarted { message },
            ),
            (CRASH, CRASHED),
        ] {
            let mut server = Server::stopped();
            server.send(Event::Request(Request::Start));
            assert_eq!(server.send(event), []);
            assert_eq!(server.state.status(), failed(failure, false));
            assert_eq!(server.state.deadline(), None);
        }
    }

    #[test]
    fn starts_a_failed_server_again_a_maximum_of_three_times_in_ten_minutes() {
        let mut server = Server::operating();
        let begin = server.now;
        for _ in 0..MAX_AUTOMATIC_STARTS {
            assert_eq!(server.send(CRASH), [Action::StopAddOns]);
            assert_eq!(server.state.status(), failed(CRASHED, true));
            assert_eq!(server.wait(), [Action::StartServer]);
            server.now += SECOND;
            server.send(Event::Ready);
        }
        server.send(CRASH);
        assert_eq!(server.state.status(), failed(CRASHED, false));

        // A start by the user is always permitted, but it does not remove the limit.
        assert_eq!(
            server.send(Event::Request(Request::Start)),
            [Action::StartServer]
        );
        server.send(Event::Ready);
        server.send(CRASH);
        assert_eq!(server.state.status(), failed(CRASHED, false));

        // The first automatic start does not count ten minutes later.
        let first_start = begin + AUTOMATIC_START_DELAY;
        server.send(Event::Request(Request::Start));
        server.send(Event::Ready);
        server.now = second_before(first_start + AUTOMATIC_START_WINDOW);
        server.send(CRASH);
        assert_eq!(server.state.status(), failed(CRASHED, false));
        server.send(Event::Request(Request::Start));
        server.send(Event::Ready);
        server.now += SECOND;
        server.send(CRASH);
        assert_eq!(server.state.status(), failed(CRASHED, true));
    }

    #[test]
    fn the_user_can_stop_an_automatic_start() {
        let mut server = Server::operating();
        server.send(CRASH);
        let start = server.state.deadline().unwrap();
        assert_eq!(server.send(Event::Request(Request::Stop)), []);
        assert_eq!(server.state.status(), failed(CRASHED, false));
        server.now = start;
        assert_eq!(server.send(Event::TimePassed), []);
        assert!(server.try_send(Event::Request(Request::Stop)).is_err());
    }

    #[test]
    fn an_early_time_event_changes_nothing() {
        let mut server = Server::stopped();
        server.send(Event::Request(Request::Start));
        server.now = second_before(server.state.deadline().unwrap());
        assert_eq!(server.send(Event::TimePassed), []);
        assert_eq!(server.state.status(), Status::Starting);
    }

    #[test]
    fn the_user_can_stop_a_start() {
        let mut server = Server::stopped();
        server.send(Event::Request(Request::Start));
        assert_eq!(server.send(Event::Request(Request::Stop)), [send_stop()]);
        server.send(Event::NotStarted {
            message: "stopped".to_owned(),
        });
        assert_eq!(server.state.status(), Status::Stopped);
    }

    #[test]
    fn work_with_the_files_ends_in_the_stopped_state() {
        let selection = Selection {
            version: Some("1.4.7".parse().unwrap()),
            accepts_unchecked_players: false,
        };
        for (request, status, action) in [
            (
                Request::Update(selection.clone()),
                Status::Updating,
                Action::UpdateServerFiles(selection),
            ),
            (Request::BackUp, Status::BackingUp, Action::BackUpWorlds),
            (
                Request::Restore(7),
                Status::Restoring,
                Action::RestoreWorlds(7),
            ),
        ] {
            let message = "the disk is full".to_owned();
            for (result, actions) in [
                (Event::Completed, vec![]),
                (
                    Event::NotCompleted {
                        message: message.clone(),
                    },
                    vec![Action::ReportProblem(message)],
                ),
            ] {
                let mut server = Server::operating();
                assert!(server.try_send(Event::Request(request.clone())).is_err());
                server.send(Event::Request(Request::Stop));
                server.send(Event::Exited { code: Some(0) });
                assert_eq!(
                    server.send(Event::Request(request.clone())),
                    std::slice::from_ref(&action)
                );
                assert_eq!(server.state.status(), status);
                assert!(server.try_send(Event::Request(Request::Start)).is_err());
                assert_eq!(server.send(result), actions);
                assert_eq!(server.state.status(), Status::Stopped);
            }
        }
    }

    #[test]
    fn a_server_that_is_not_fully_removed_cannot_start() {
        let mut server = Server::stopped();
        assert_eq!(
            server.send(Event::Request(Request::Remove)),
            [Action::RemoveServer]
        );
        server.send(Event::NotCompleted {
            message: "a file is in use".to_owned(),
        });
        assert_eq!(server.state.status(), Status::Absent);
        assert!(server.try_send(Event::Request(Request::Start)).is_err());
        server.send(Event::Request(Request::Remove));
        server.send(Event::Completed);
        assert_eq!(server.state.status(), Status::Absent);
    }

    #[test]
    fn the_stop_command_in_the_console_is_a_stop() {
        let mut server = Server::operating();
        let say = Request::Console(console("say hello"));
        assert_eq!(
            server.send(Event::Request(say)),
            [Action::SendToConsole(console("say hello"))]
        );
        assert_eq!(server.state.status(), Status::Operating);
        assert_eq!(
            server.send(Event::Request(Request::Console(console(" exit ")))),
            [Action::StopAddOns, send_stop()]
        );
        server.send(Event::Exited { code: Some(0) });
        assert_eq!(server.state.status(), Status::Stopped);
    }

    fn requests() -> [Request; 9] {
        [
            Request::Install(Selection::default()),
            Request::Start,
            Request::Stop,
            Request::StopByForce,
            Request::Update(Selection::default()),
            Request::Remove,
            Request::BackUp,
            Request::Restore(7),
            Request::Console(console("say hello")),
        ]
    }

    #[test]
    fn each_state_permits_only_its_requests() {
        let mut starting = Server::stopped();
        starting.send(Event::Request(Request::Start));
        let mut stopping = Server::operating();
        stopping.send(Event::Request(Request::Stop));
        let mut overdue = Server::operating();
        overdue.send(Event::Request(Request::Stop));
        overdue.wait();
        let mut starts_again = Server::operating();
        starts_again.send(CRASH);
        let mut failed = Server::operating();
        failed.send(CRASH);
        failed.send(Event::Request(Request::Stop));

        let phase = |phase: Phase| Server::new(phase.into());
        for (server, permitted) in [
            (phase(Phase::Absent), "100001 00 0"),
            (phase(Phase::Installing), "000000 00 0"),
            (phase(Phase::Stopped), "010011 11 0"),
            (starting, "001000 00 1"),
            (Server::operating(), "001000 00 1"),
            (stopping, "000000 00 1"),
            (overdue, "000100 00 1"),
            (failed, "010011 11 0"),
            (starts_again, "011011 11 0"),
            (phase(Phase::Updating), "000000 00 0"),
            (phase(Phase::BackingUp), "000000 00 0"),
            (phase(Phase::Restoring), "000000 00 0"),
            (phase(Phase::Removing), "000000 00 0"),
        ] {
            let status = server.state.status();
            let expected = permitted.chars().filter(|flag| *flag != ' ');
            for (request, flag) in requests().into_iter().zip(expected) {
                let event = Event::Request(request.clone());
                let result = step(&server.state, event, &server.game, server.now);
                assert_eq!(result.is_ok(), flag == '1', "{status:?} {request:?}");
                if let Err(error) = result {
                    let status = status.clone();
                    assert_eq!(error, NotPermitted { request, status });
                }
            }
        }
    }

    /// Does many random events, and examines the rules that protect the worlds.
    ///
    /// The numbers come from a fixed start value, so each run is the same.
    #[test]
    fn no_sequence_of_events_breaks_the_rules() {
        let mut server = Server::new(ServerState::absent());
        let mut random = 1_u64;
        let mut next = |limit: usize| {
            // The constants of Knuth's MMIX generator. The high bits are the best ones.
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(random >> 33).unwrap() % limit
        };
        let mut process_exists = false;
        let mut work_exists = false;
        let mut add_ons_operate = false;
        let mut automatic_starts: Vec<Instant> = Vec::new();
        let mut visited = std::collections::BTreeMap::new();

        for _ in 0..200_000 {
            let message = "a problem".to_owned();
            // A real daemon sends an exit only if a process exists. A server that was ready did start.
            let event = match next(15) {
                index @ 0..9 => Event::Request(requests()[index].clone()),
                9 if work_exists => Event::Completed,
                10 if work_exists => Event::NotCompleted { message },
                11 => Event::Ready,
                12 if process_exists && !add_ons_operate => Event::NotStarted { message },
                13 if process_exists => CRASH,
                _ => Event::TimePassed,
            };
            server.now += SECOND * u32::try_from(next(90)).unwrap();
            if matches!(event, Event::NotStarted { .. } | Event::Exited { .. }) {
                process_exists = false;
            }
            if matches!(event, Event::Completed | Event::NotCompleted { .. }) {
                work_exists = false;
            }
            let before = server.state.status();
            let is_request = matches!(event, Event::Request(_));
            let Ok(actions) = server.try_send(event) else {
                continue;
            };
            for action in actions {
                match action {
                    Action::StartServer => {
                        assert!(!process_exists, "two processes would use one world");
                        assert!(!work_exists, "the files are in use");
                        process_exists = true;
                        if !is_request {
                            automatic_starts.push(server.now);
                        }
                    }
                    Action::InstallServerFiles(_)
                    | Action::UpdateServerFiles(_)
                    | Action::BackUpWorlds
                    | Action::RestoreWorlds(_)
                    | Action::RemoveServer => {
                        assert!(!process_exists && !work_exists, "the files are in use");
                        work_exists = true;
                    }
                    Action::StopByForce => {
                        assert_eq!(before, Status::Stopping { overdue: true });
                    }
                    Action::SendToConsole(_) => {
                        assert!(process_exists);
                        let is_stop = matches!(server.state.status(), Status::Stopping { .. });
                        assert!(!(is_stop && add_ons_operate), "the add-ons must stop first");
                    }
                    Action::StartAddOns => add_ons_operate = true,
                    Action::StopAddOns => add_ons_operate = false,
                    Action::AskToStopByForce | Action::ReportProblem(_) => {}
                }
            }
            let status = server.state.status();
            assert_eq!(add_ons_operate, status == Status::Operating);
            let must_exist = matches!(
                status,
                Status::Starting | Status::Operating | Status::Stopping { .. }
            );
            assert_eq!(process_exists, must_exist);
            let recent = automatic_starts
                .iter()
                .filter(|start| server.now - **start < AUTOMATIC_START_WINDOW);
            assert!(recent.count() <= MAX_AUTOMATIC_STARTS);
            *visited.entry(format!("{status:?}")).or_insert(0) += 1;
        }
        // 11 states. `Stopping` and `Failed` have more than one form.
        assert!(visited.len() >= 15, "{visited:#?}");
        assert!(automatic_starts.len() > 100);
    }
}
