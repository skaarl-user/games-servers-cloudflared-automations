//! The commands for the backups.

use std::time::{SystemTime, UNIX_EPOCH};

use gsm_core::{
    config::ServerName,
    message::{BackupSummary, Command, Reply},
    server::Status,
};

use crate::{
    arguments::Backup,
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, age, ask, bytes, show, table},
    wait,
};

pub(crate) async fn run(daemon: &mut Daemon, command: Backup) -> Result<(), Failure> {
    match command {
        Backup::Create { server } => {
            let command = Command::BackUpServer {
                server: server.clone(),
            };
            let is_active = |status: &Status| *status == Status::BackingUp;
            let message = "The software copies the worlds.";
            let outcome = wait::work(daemon, &server, command, message, is_active).await?;
            outcome.require_no_problem().map(drop)
        }
        Backup::List { server } => show_list(daemon, server).await,
        Backup::Restore {
            server,
            backup,
            confirm,
        } => restore(daemon, server, backup, confirm).await,
    }
}

async fn list(daemon: &mut Daemon, server: &ServerName) -> Result<Vec<BackupSummary>, Failure> {
    let command = Command::ListBackups {
        server: server.clone(),
    };
    match daemon.request(command).await? {
        Reply::Backups(backups) => Ok(backups),
        _ => Err(UNEXPECTED.into()),
    }
}

async fn show_list(daemon: &mut Daemon, server: ServerName) -> Result<(), Failure> {
    let backups = list(daemon, &server).await?;
    if backups.is_empty() {
        return show("This server has no backups.");
    }
    let now = now();
    let mut rows = vec![["BACKUP", "AGE", "VERSION", "SIZE", "FILE"].map(str::to_owned)];
    rows.extend(backups.into_iter().map(|backup| {
        [
            backup.backup.to_string(),
            age(backup.backup, now),
            backup.version.to_string(),
            bytes(backup.bytes),
            backup.path,
        ]
    }));
    show(table(&rows))
}

async fn restore(
    daemon: &mut Daemon,
    server: ServerName,
    number: Option<u64>,
    confirmation: Option<String>,
) -> Result<(), Failure> {
    let name = server.as_str().to_owned();
    let mut backups = list(daemon, &server).await?.into_iter();
    let backup = match number {
        None => backups.next(),
        Some(number) => backups.find(|backup| backup.backup == number),
    };
    let backup = backup.ok_or_else(|| {
        format!("the server has no such backup. To see the backups, use `gsm backup list {name}`")
    })?;
    let age = age(backup.backup, now());
    let confirmation = match confirmation {
        Some(confirmation) => confirmation,
        None => ask(
            &format!(
                "This replaces the world of the server with the backup from {age}. \
                 To continue, type `{name}`:"
            ),
            &format!("the option `--confirm {name}`"),
        )?,
    };
    if confirmation != name {
        return Err(
            "the confirmation is not the name of the server. The software changed nothing".into(),
        );
    }
    let command = Command::RestoreBackup {
        server: server.clone(),
        backup: backup.backup,
    };
    let is_active = |status: &Status| *status == Status::Restoring;
    let message = "The software replaces the world.";
    let outcome = wait::work(daemon, &server, command, message, is_active).await?;
    outcome.require_no_problem()?;
    show(format!("The server `{name}` has the world from {age}."))
}

/// The present time in milliseconds after 1970, as in the number of a backup.
fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .unwrap_or(0)
}
