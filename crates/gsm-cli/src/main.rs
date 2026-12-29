//! The command-line interface of the game server manager.
//!
//! It sends the commands of the user to the daemon, and it shows the results.
//! It has no access to the games, the network, or the files of the servers.
#![forbid(unsafe_code)]

mod arguments;
mod backups;
mod configuration;
mod console;
mod daemon;
mod dependencies;
mod servers;
mod terminal;
mod wait;

use std::process::ExitCode;

use clap::Parser;
use gsm_core::message;

use arguments::{Arguments, Command, Work};
use daemon::Daemon;
use terminal::{Failure, sentence, show};

fn main() -> ExitCode {
    let command = Arguments::parse().command;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let result = runtime
        .map_err(Failure::from)
        .and_then(|runtime| runtime.block_on(run(command)));
    match result {
        // The reader can stop early, for example `gsm config show | head -1`.
        Ok(()) | Err(Failure::OutputClosed) => ExitCode::SUCCESS,
        Err(Failure::Message(message)) => {
            eprintln!("Error: {}", sentence(&message));
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Command) -> Result<(), Failure> {
    let command = match command {
        Command::Daemon(command) => return control_daemon(&command).await,
        Command::Work(command) => command,
    };
    let daemon = &mut Daemon::start().await?;
    if daemon.version != env!("CARGO_PKG_VERSION") {
        terminal::warn(&format!(
            "the daemon has the version {}, but this program has the version {}. \
             Stop the daemon with `gsm daemon stop`. The next command then starts the new version",
            daemon.version,
            env!("CARGO_PKG_VERSION")
        ))?;
    }
    match command {
        Work::Games => servers::list_games(daemon).await,
        Work::Versions { game } => servers::list_versions(daemon, game).await,
        Work::List => servers::list(daemon).await,
        Work::Create { server, game } => servers::create(daemon, server, game).await,
        Work::Install { server, files } => servers::install(daemon, server, files).await,
        Work::Start { server } => servers::start(daemon, server).await,
        Work::Stop { server, force } => servers::stop(daemon, server, force).await,
        Work::Update { server, files } => servers::update(daemon, server, files).await,
        Work::Remove { server, confirm } => servers::remove(daemon, server, confirm).await,
        Work::Console { server, command } => console::open(daemon, server, &command).await,
        Work::Log { server, follow } => console::show_log(daemon, server, follow).await,
        Work::Password { server, new } => servers::password(daemon, server, new).await,
        Work::Settings { server } => configuration::settings(daemon, server).await,
        Work::Backup(command) => backups::run(daemon, command).await,
        Work::Config(command) => configuration::run(daemon, command).await,
        Work::Dependency(command) => dependencies::run(daemon, command).await,
    }
}

/// Shows or stops the daemon. These commands do not start it.
async fn control_daemon(command: &arguments::Daemon) -> Result<(), Failure> {
    let Some(mut daemon) = Daemon::find().await? else {
        return show("The daemon does not operate. The next command starts it.");
    };
    match command {
        arguments::Daemon::Status => {
            show(format!(
                "The daemon operates. Its version is {}.",
                daemon.version
            ))?;
            servers::list(&mut daemon).await
        }
        arguments::Daemon::Stop => {
            daemon.order(message::Command::StopDaemon).await?;
            show("The daemon saves the worlds and stops all servers.")?;
            wait::for_end(&mut daemon).await?;
            show("The daemon stopped.")
        }
    }
}
