//! The log and the console of a server.

use std::{io, time::Duration};

use gsm_core::{
    config::ServerName,
    message::{Command, Event, Reply},
    server::Status,
    text::{ConsoleLine, LogLine},
};
use tokio::{
    sync::mpsc,
    time::{Instant, timeout_at},
};

use crate::{
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, notice, show, warn},
};

/// The time in which the program shows the output after one command.
const ANSWER_TIME: Duration = Duration::from_secs(1);

/// Sends one command, or lets the user type commands.
pub(crate) async fn open(
    daemon: &mut Daemon,
    server: ServerName,
    command: &[String],
) -> Result<(), Failure> {
    if command.is_empty() {
        return converse(daemon, server).await;
    }
    send(daemon, &server, &command.join(" ")).await?;
    let end = Instant::now() + ANSWER_TIME;
    while let Ok(event) = timeout_at(end, daemon.event()).await {
        show_event(event?, &server)?;
    }
    Ok(())
}

async fn send(daemon: &mut Daemon, server: &ServerName, line: &str) -> Result<(), String> {
    let command = Command::SendToConsole {
        server: server.clone(),
        line: line.parse::<ConsoleLine>()?,
    };
    daemon.order(command).await
}

/// Shows the output of the server, and sends each line that the user types.
async fn converse(daemon: &mut Daemon, server: ServerName) -> Result<(), Failure> {
    show_lines(&read(daemon, &server).await?)?;
    show(
        "[gsm] Type a command of the game, and press Enter. To close the console, press Ctrl+C. \
         The server continues.",
    )?;
    let mut lines = typed_lines();
    loop {
        tokio::select! {
            line = lines.recv() => match line {
                Some(line) if line.trim().is_empty() => {}
                // The user can correct the command.
                Some(line) => if let Err(message) = send(daemon, &server, &line).await {
                    warn(&message)?;
                },
                None => return Ok(()),
            },
            event = daemon.event() => {
                if let ControlFlow::End = show_event(event?, &server)? {
                    return show("[gsm] The server does not operate now.");
                }
            }
        }
    }
}

/// Reads the lines from the keyboard. A thread does this, because the operating system cannot stop such a read.
fn typed_lines() -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lines() {
            let Ok(line) = line else { return };
            if sender.blocking_send(line).is_err() {
                return;
            }
        }
    });
    receiver
}

/// Shows the newest lines of the log.
pub(crate) async fn show_log(
    daemon: &mut Daemon,
    server: ServerName,
    follow: bool,
) -> Result<(), Failure> {
    show_lines(&read(daemon, &server).await?)?;
    if !follow {
        return Ok(());
    }
    loop {
        show_event(daemon.event().await?, &server)?;
    }
}

/// Shows the last lines of the log after a failure.
pub(crate) async fn show_last_lines(
    daemon: &mut Daemon,
    server: &ServerName,
    number: usize,
) -> Result<(), Failure> {
    let lines = read(daemon, server).await?;
    show("The last lines of the log:")?;
    show_lines(&lines[lines.len().saturating_sub(number)..])
}

async fn read(daemon: &mut Daemon, server: &ServerName) -> Result<Vec<LogLine>, Failure> {
    let command = Command::ReadLog {
        server: server.clone(),
    };
    let Reply::Log(lines) = daemon.request(command).await? else {
        return Err(UNEXPECTED.into());
    };
    // The answer contains all earlier lines.
    daemon.old_events();
    Ok(lines)
}

fn show_lines(lines: &[LogLine]) -> Result<(), Failure> {
    lines.iter().try_for_each(|line| show(line.as_str()))
}

enum ControlFlow {
    Continue,
    End,
}

/// Shows the event if it is about this server. Tells if the server can still answer.
fn show_event(event: Event, name: &ServerName) -> Result<ControlFlow, Failure> {
    match event {
        Event::LogLine { server, line } if server == *name => show(line.as_str())?,
        Event::ServerNotice { server, message } if server == *name => notice(&message)?,
        Event::ServerProblem { server, message } if server == *name => warn(&message)?,
        Event::ServerChanged(summary) if summary.server == *name => {
            return Ok(match summary.status {
                Status::Starting | Status::Operating | Status::Stopping { .. } => {
                    ControlFlow::Continue
                }
                _ => ControlFlow::End,
            });
        }
        Event::ServerRemoved { server } if server == *name => return Ok(ControlFlow::End),
        _ => {}
    }
    Ok(ControlFlow::Continue)
}
