//! The commands for the games and the game servers.

use gsm_core::{
    config::{Access, GameId, ServerName},
    game::AccessControl,
    message::{Command, Removal, Reply, ServerSummary, VersionSummary},
    server::{Failure as ServerFailure, Selection, Status},
};

use crate::{
    arguments::{Files, dependency_name},
    console,
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, ask, confirm, notice, sentence, show, table, warn},
    wait::{self, Outcome},
};

/// The number of log lines that the program shows after a failure.
const FAILURE_LINES: usize = 15;

pub(crate) async fn list_games(daemon: &mut Daemon) -> Result<(), Failure> {
    let Reply::Games(games) = daemon.request(Command::ListGames).await? else {
        return Err(UNEXPECTED.into());
    };
    let mut rows = vec![["GAME", "NAME"].map(str::to_owned)];
    rows.extend(games.into_iter().map(|game| [game.id.into(), game.name]));
    show(table(&rows))
}

pub(crate) async fn list_versions(daemon: &mut Daemon, game: GameId) -> Result<(), Failure> {
    let mut has_unchecked = false;
    for VersionSummary {
        version,
        access_control,
    } in versions(daemon, game).await?
    {
        if access_control == AccessControl::UncheckedAllowlist {
            has_unchecked = true;
            show(format!("{version}  (*)"))?;
        } else {
            show(version)?;
        }
    }
    if has_unchecked {
        show("\n(*) This version cannot examine the accounts of the players.")?;
    }
    Ok(())
}

async fn versions(daemon: &mut Daemon, game: GameId) -> Result<Vec<VersionSummary>, Failure> {
    match daemon.request(Command::ListVersions { game }).await? {
        Reply::Versions(versions) => Ok(versions),
        _ => Err(UNEXPECTED.into()),
    }
}

pub(crate) async fn list(daemon: &mut Daemon) -> Result<(), Failure> {
    let (servers, problem) = wait::list(daemon).await?;
    if let Some(problem) = problem {
        warn(&problem)?;
    } else if servers.is_empty() {
        return show("There are no servers. To make one, use `gsm create SERVER GAME`");
    }
    let mut rows = vec![["SERVER", "GAME", "STATUS", "VERSION", "PORT"].map(str::to_owned)];
    rows.extend(servers.iter().map(|server| {
        let version = server.version.as_ref();
        [
            server.server.as_str().to_owned(),
            server.game.as_str().to_owned(),
            status(&server.status).to_owned(),
            version.map_or_else(|| "-".to_owned(), ToString::to_string),
            server.port.get().to_string(),
        ]
    }));
    show(table(&rows))?;
    for server in servers {
        let name = server.server.as_str();
        if let Status::Failed { failure, .. } = &server.status {
            show(format!("\n{name}: {}", sentence(&failure.to_string())))?;
        }
        if let Some(dependency) = server.missing_dependency {
            show(format!(
                "\n{name}: This server needs {dependency}. To install it, use `gsm dependency install {}`",
                dependency_name(dependency)
            ))?;
        }
    }
    Ok(())
}

fn status(status: &Status) -> &'static str {
    match status {
        Status::Absent => "not installed",
        Status::Installing => "installing",
        Status::Stopped => "stopped",
        Status::Starting => "starting",
        Status::Operating => "operating",
        Status::Stopping { overdue: false } => "stopping",
        Status::Stopping { overdue: true } => "does not stop",
        Status::Failed {
            starts_again: true, ..
        } => "failed, starts again",
        Status::Failed { .. } => "failed",
        Status::Updating => "updating",
        Status::BackingUp => "making a backup",
        Status::Restoring => "restoring a backup",
        Status::Removing => "removing",
    }
}

pub(crate) async fn create(
    daemon: &mut Daemon,
    server: ServerName,
    game: GameId,
) -> Result<(), Failure> {
    let name = server.as_str().to_owned();
    daemon.order(Command::CreateServer { server, game }).await?;
    show(format!("The server `{name}` is in the configuration."))?;
    show(format!(
        "Next step: install its files with `gsm install {name}`"
    ))
}

pub(crate) async fn install(
    daemon: &mut Daemon,
    server: ServerName,
    files: Files,
) -> Result<(), Failure> {
    let selection = select(daemon, &server, files).await?;
    let command = Command::InstallServer {
        server: server.clone(),
        selection,
    };
    let message = "The software gets the server files and verifies them.";
    let is_active = |status: &Status| *status == Status::Installing;
    let outcome = wait::work(daemon, &server, command, message, is_active).await?;
    show_installed(outcome)
}

pub(crate) async fn update(
    daemon: &mut Daemon,
    server: ServerName,
    files: Files,
) -> Result<(), Failure> {
    let selection = select(daemon, &server, files).await?;
    let command = Command::UpdateServer {
        server: server.clone(),
        selection,
    };
    let message = "The software searches for a new version. Before the update, it makes a backup.";
    let is_active = |status: &Status| *status == Status::Updating;
    let outcome = wait::work(daemon, &server, command, message, is_active).await?;
    show_installed(outcome)
}

fn show_installed(outcome: Outcome) -> Result<(), Failure> {
    let server = outcome.require_no_problem()?.server;
    let Some(server) = server else {
        return Err("a different program removed the server".into());
    };
    let name = server.server.as_str();
    if let Some(version) = &server.version {
        show(format!("The server `{name}` has the version {version}."))?;
    }
    match server.missing_dependency {
        Some(dependency) => show(format!(
            "This server needs {dependency}. Next step: install it with `gsm dependency install {}`",
            dependency_name(dependency)
        )),
        None => show(format!("Next step: start it with `gsm start {name}`")),
    }
}

/// Gets the approvals of the user that the installation needs.
async fn select(
    daemon: &mut Daemon,
    server: &ServerName,
    files: Files,
) -> Result<Selection, Failure> {
    let summary = wait::require(daemon, server).await?;
    accept_agreement(daemon, &summary, files.accept_agreement).await?;
    let accepts_unchecked_players = match &files.version {
        // The newest version always examines the accounts.
        None => files.accept_unchecked_players,
        Some(version) => {
            let versions = versions(daemon, summary.game).await?;
            let found = versions.into_iter().find(|found| found.version == *version);
            let found = found.ok_or_else(|| {
                format!("the software cannot install the version {version} of this game")
            })?;
            found.access_control == AccessControl::UncheckedAllowlist
                && (files.accept_unchecked_players || accept_unchecked_players()?)
        }
    };
    Ok(Selection {
        version: files.version,
        accepts_unchecked_players,
    })
}

/// Shows the agreement of the game. Only the user can accept it.
async fn accept_agreement(
    daemon: &mut Daemon,
    server: &ServerSummary,
    accepted: Option<String>,
) -> Result<(), Failure> {
    let Some(agreement) = &server.missing_agreement else {
        return Ok(());
    };
    if accepted.is_none() {
        show(format!(
            "The vendor of this game has an agreement for each person who hosts a server.\n{}: {}",
            agreement.name, agreement.url
        ))?;
        let option = format!("the option `--accept-agreement {}`", agreement.url);
        if !confirm(
            "Did you read this agreement, and do you accept it?",
            &option,
        )? {
            return Err("without this agreement, the software cannot install the server".into());
        }
    }
    let command = Command::AcceptAgreement {
        server: server.server.clone(),
        agreement: accepted.unwrap_or_else(|| agreement.url.clone()),
    };
    Ok(daemon.order(command).await?)
}

fn accept_unchecked_players() -> Result<bool, Failure> {
    warn(
        "this version cannot examine the accounts of the players. \
         A person who knows a name in the list of players can use this name",
    )?;
    let option = "the option `--accept-unchecked-players`";
    if confirm("Do you want to install this version?", option)? {
        Ok(true)
    } else {
        Err("the software installed nothing".into())
    }
}

pub(crate) async fn start(daemon: &mut Daemon, server: ServerName) -> Result<(), Failure> {
    let name = server.as_str();
    let message = format!("The server `{name}` starts. The first start can take some minutes.");
    let command = Command::StartServer {
        server: server.clone(),
    };
    let is_active = |status: &Status| {
        matches!(
            status,
            Status::Starting | Status::Stopping { overdue: false }
        )
    };
    let outcome = wait::work(daemon, &server, command, &message, is_active).await?;
    let Some(summary) = outcome.server else {
        return Err("a different program removed the server".into());
    };
    match summary.status {
        Status::Operating => show_operating(&summary),
        Status::Failed {
            failure,
            starts_again,
        } => {
            if !matches!(failure, ServerFailure::NotStarted { .. }) {
                console::show_last_lines(daemon, &server, FAILURE_LINES).await?;
            }
            let next = if starts_again {
                format!(
                    ". The software starts it again automatically. To prevent this, use `gsm stop {name}`"
                )
            } else if let Some(dependency) = summary.missing_dependency {
                let dependency = dependency_name(dependency);
                format!(". Next step: `gsm dependency install {dependency}`")
            } else {
                String::new()
            };
            Err(format!("{failure}{next}").into())
        }
        _ => Err("the server stopped before it was ready".into()),
    }
}

/// Tells the user how the players can connect.
fn show_operating(server: &ServerSummary) -> Result<(), Failure> {
    let (name, port) = (server.server.as_str(), server.port.get());
    show(format!("The server `{name}` operates."))?;
    match server.access {
        Access::ThisComputer => show(format!(
            "Players on this computer can connect to `localhost:{port}`.\n\
             To permit players in your local network, use `gsm config set servers.{name}.access local-network`"
        ))?,
        Access::LocalNetwork => show(format!(
            "Players in your local network can connect to the address of this computer, with the port {port}."
        ))?,
    }
    match server.access_control {
        Some(AccessControl::Password) => show(format!(
            "The players need a password. To see it, use `gsm password {name}`"
        )),
        Some(AccessControl::Allowlist | AccessControl::UncheckedAllowlist) => show(format!(
            "Only the players in the list of the server can join. \
             To add a player, use `gsm console {name} whitelist add PLAYER`"
        )),
        None => Ok(()),
    }
}

pub(crate) async fn stop(
    daemon: &mut Daemon,
    server: ServerName,
    force: bool,
) -> Result<(), Failure> {
    let is_active = |status: &Status| *status == Status::Stopping { overdue: false };
    let name = server.as_str();
    let present = wait::require(daemon, &server).await?.status;
    let mut outcome = if matches!(present, Status::Stopping { .. }) {
        wait::for_status(daemon, &server, is_active).await?
    } else {
        let message = format!("The server `{name}` saves the world and stops.");
        let command = Command::StopServer {
            server: server.clone(),
        };
        wait::work(daemon, &server, command, &message, is_active).await?
    };
    let is_overdue = |outcome: &Outcome| {
        let server = outcome.server.as_ref();
        server.is_some_and(|server| server.status == Status::Stopping { overdue: true })
    };
    if is_overdue(&outcome) {
        let option = format!("`gsm stop {name} --force`");
        let question = "The server does not stop in its time limit. If the software stops it by force, \
                        the world can lose its last changes. Do you want this?";
        if !force && !confirm(question, &option)? {
            return Err("the server continues to stop".into());
        }
        let command = Command::StopServerByForce {
            server: server.clone(),
        };
        let message = "The software stops the server by force.";
        let is_active = |status: &Status| matches!(status, Status::Stopping { .. });
        outcome = wait::work(daemon, &server, command, message, is_active).await?;
    }
    outcome.require_no_problem()?;
    show(format!("The server `{name}` stopped."))
}

pub(crate) async fn remove(
    daemon: &mut Daemon,
    server: ServerName,
    confirmation: Option<String>,
) -> Result<(), Failure> {
    let name = server.as_str().to_owned();
    wait::require(daemon, &server).await?;
    let confirmation = match confirmation {
        Some(confirmation) => confirmation,
        None => ask(
            &format!(
                "This deletes the server and its worlds. The backups stay. To continue, type `{name}`:"
            ),
            &format!("the option `--confirm {name}`"),
        )?,
    };
    let removal = Removal::confirm(server.clone(), &confirmation)?;
    // After the state `Absent`, the daemon also removes the server from the configuration.
    let is_active = |status: &Status| matches!(status, Status::Removing);
    let command = Command::RemoveServer(removal);
    let message = "The software deletes the server.";
    let outcome = wait::work(daemon, &server, command, message, is_active).await?;
    outcome.require_no_problem()?;
    // The answer comes after all work of the daemon with this server.
    let is_present = wait::find(daemon, &server).await?.is_some();
    for event in daemon.old_events() {
        if let gsm_core::message::Event::ServerNotice { message, .. } = event {
            notice(&message)?;
        }
    }
    if !is_present {
        show(format!("The server `{name}` does not exist now."))?;
    }
    Ok(())
}

pub(crate) async fn password(
    daemon: &mut Daemon,
    server: ServerName,
    is_new: bool,
) -> Result<(), Failure> {
    let command = if is_new {
        Command::RenewPassword { server }
    } else {
        Command::ShowPassword { server }
    };
    match daemon.request(command).await? {
        Reply::Password(password) => show(password.expose()),
        _ => Err(UNEXPECTED.into()),
    }
}
