//! The wait for the result of longer work.

use gsm_core::{
    config::ServerName,
    message::{Command, Event, Reply, ServerSummary},
    server::Status,
};

use crate::{
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, ProgressLine, notice, show, warn},
};

/// The result of the work with a server.
#[derive(Debug)]
pub(crate) struct Outcome {
    /// The data of the server after the work. `None` if the server does not exist now.
    pub(crate) server: Option<ServerSummary>,
    /// The cause of a failure that the state of the server does not show.
    pub(crate) problem: Option<String>,
}

/// Lists all servers. The second value is a problem with the present configuration.
pub(crate) async fn list(
    daemon: &mut Daemon,
) -> Result<(Vec<ServerSummary>, Option<String>), Failure> {
    match daemon.request(Command::ListServers).await? {
        Reply::Servers { servers, problem } => Ok((servers, problem)),
        _ => Err(UNEXPECTED.into()),
    }
}

/// The data of one server.
pub(crate) async fn find(
    daemon: &mut Daemon,
    server: &ServerName,
) -> Result<Option<ServerSummary>, Failure> {
    let (servers, _) = list(daemon).await?;
    let mut servers = servers.into_iter();
    Ok(servers.find(|summary| summary.server == *server))
}

/// The data of a server that must exist.
pub(crate) async fn require(
    daemon: &mut Daemon,
    server: &ServerName,
) -> Result<ServerSummary, Failure> {
    let (servers, problem) = list(daemon).await?;
    let mut servers = servers.into_iter();
    let found = servers.find(|summary| summary.server == *server);
    found.ok_or_else(|| {
        // The daemon possibly does not know the server, because it cannot read the configuration.
        let missing = format!(
            "there is no server with the name `{}`. To see your servers, use `gsm list`",
            server.as_str()
        );
        problem.unwrap_or(missing).into()
    })
}

/// Sends a command, and waits until the server leaves the states of `is_active`.
///
/// The user sees `message` after the daemon accepted the command.
pub(crate) async fn work(
    daemon: &mut Daemon,
    server: &ServerName,
    command: Command,
    message: &str,
    is_active: fn(&Status) -> bool,
) -> Result<Outcome, Failure> {
    daemon.old_events();
    daemon.order(command).await?;
    show(message)?;
    for_status(daemon, server, is_active).await
}

/// Waits until the server leaves the states of `is_active`. Shows the messages about this server.
pub(crate) async fn for_status(
    daemon: &mut Daemon,
    server: &ServerName,
    is_active: fn(&Status) -> bool,
) -> Result<Outcome, Failure> {
    // This answer is newer than all events before it.
    let mut outcome = Outcome {
        server: find(daemon, server).await?,
        problem: None,
    };
    let mut progress = ProgressLine::default();
    for event in daemon.old_events() {
        match event {
            Event::ServerChanged(_) | Event::ServerRemoved { .. } => {}
            event => outcome.add(event, server, &mut progress)?,
        }
    }
    while outcome
        .server
        .as_ref()
        .is_some_and(|server| is_active(&server.status))
    {
        let event = daemon.event().await?;
        outcome.add(event, server, &mut progress)?;
    }
    progress.clear()?;
    Ok(outcome)
}

impl Outcome {
    /// Puts the information of an event into the result.
    fn add(
        &mut self,
        event: Event,
        name: &ServerName,
        progress: &mut ProgressLine,
    ) -> Result<(), Failure> {
        match event {
            Event::ServerChanged(summary) if summary.server == *name => self.server = Some(summary),
            Event::ServerRemoved { server } if server == *name => self.server = None,
            Event::ServerProblem { server, message } if server == *name => {
                self.problem = Some(message);
            }
            Event::ServerNotice { server, message } if server == *name => {
                progress.clear()?;
                notice(&message)?;
            }
            Event::Progress {
                server,
                done,
                total,
            } if server == *name => progress.set(done, total)?,
            _ => {}
        }
        Ok(())
    }

    /// Changes a problem into an error.
    pub(crate) fn require_no_problem(self) -> Result<Self, Failure> {
        match self.problem {
            Some(problem) => Err(problem.into()),
            None => Ok(self),
        }
    }
}

/// Waits until the daemon ends. Tells the user about each server that does not stop.
pub(crate) async fn for_end(daemon: &mut Daemon) -> Result<(), Failure> {
    let warn_about = |server: &ServerSummary| {
        if server.status == (Status::Stopping { overdue: true }) {
            let name = server.server.as_str();
            warn(&format!(
                "the server `{name}` does not stop in its time limit. Wait, or use `gsm stop {name} --force` \
                 in a different terminal"
            ))
        } else {
            Ok(())
        }
    };
    while let Some(event) = daemon.next_event().await? {
        if let Event::ServerChanged(server) = event {
            warn_about(&server)?;
        }
    }
    Ok(())
}
