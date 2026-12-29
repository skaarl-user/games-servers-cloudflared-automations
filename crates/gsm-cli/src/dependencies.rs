//! The commands for the programs that the game servers need.

use gsm_core::{
    dependency::{Dependency, InstallationMethod, InstallationStart},
    message::{Command, Event, Reply},
};

use crate::{
    arguments::{DependencyCommand, dependency_name},
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, ask, sentence, show, warn},
};

pub(crate) async fn run(daemon: &mut Daemon, command: DependencyCommand) -> Result<(), Failure> {
    match command {
        DependencyCommand::List { dependency } => list(daemon, dependency).await.map(drop),
        DependencyCommand::Install { dependency, method } => {
            install(daemon, dependency, method).await
        }
    }
}

/// Shows the methods of this computer, and gives them.
async fn list(
    daemon: &mut Daemon,
    dependency: Dependency,
) -> Result<Vec<InstallationMethod>, Failure> {
    let command = Command::ListInstallationMethods { dependency };
    let Reply::InstallationMethods { methods, problems } = daemon.request(command).await? else {
        return Err(UNEXPECTED.into());
    };
    for problem in problems {
        warn(&problem)?;
    }
    if methods.is_empty() {
        return Err(format!("this computer has no method to install {dependency}").into());
    }
    for method in &methods {
        show(describe(method))?;
    }
    Ok(methods)
}

fn describe(method: &InstallationMethod) -> String {
    let recommended = if method.recommended {
        " (recommended)"
    } else {
        ""
    };
    let administrator = if method.needs_administrator {
        "necessary"
    } else {
        "not necessary"
    };
    let version = method.version.as_deref().unwrap_or("not known");
    let mut text = format!(
        "{}{recommended}\n  Source: {}\n  Publisher: {}\n  Version: {version}\n  \
         Administrator rights: {administrator}\n  Updates: {}",
        method.id, method.source, method.publisher, method.updated_by
    );
    if let InstallationStart::User { command } = &method.start {
        text.push_str("\n  Your command: ");
        text.push_str(command);
    }
    text
}

async fn install(
    daemon: &mut Daemon,
    dependency: Dependency,
    method: Option<String>,
) -> Result<(), Failure> {
    let methods = list(daemon, dependency).await?;
    let id = match method {
        Some(id) => id,
        None => ask(
            "Type the name of the method that you want:",
            &format!(
                "`gsm dependency install {} --method METHOD`",
                dependency_name(dependency)
            ),
        )?,
    };
    let method = methods.into_iter().find(|method| method.id == id);
    let method = method.ok_or_else(|| format!("`{id}` is not one of these methods"))?;
    if let InstallationStart::User { command } = method.start {
        // The package manager of Linux needs a password. This software never asks for it.
        return show(format!(
            "\nTo install {dependency}, type this command:\n{command}"
        ));
    }
    show(format!("\nThe software installs {dependency}."))?;
    daemon
        .order(Command::StartInstallation {
            dependency,
            method: method.id,
        })
        .await?;
    loop {
        let event = daemon.event().await?;
        if let Event::InstallationEnded {
            dependency: ended,
            problem,
        } = event
            && ended == dependency
        {
            return match problem {
                Some(problem) => Err(problem.into()),
                None => show(sentence(&format!("{dependency} is on this computer now"))),
            };
        }
    }
}
