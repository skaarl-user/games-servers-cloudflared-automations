//! The daemon. It owns the game servers, and the clients send it their commands (ADR 0001).
//!
//! A client starts the daemon automatically. It stops when no client, no game server, and no work needs it.
#![forbid(unsafe_code)]

mod clients;
mod config_files;
mod daemon_log;
mod directories;
mod manager;
mod output;
mod records;
mod running;
mod server_log;
mod work;

use std::{env, io, process::ExitCode, time::Duration};

use gsm_deps::Computer;
use gsm_os::local::{Address, Listener};
use tokio::sync::{mpsc, oneshot};

use config_files::ConfigDirectories;
use directories::Directories;
use manager::{Environment, Input, Manager};

/// The time to send the last messages to the clients.
const LAST_MESSAGES_LIMIT: Duration = Duration::from_secs(5);
const LAUNCHER: &str = if cfg!(windows) {
    "gsm-launcher.exe"
} else {
    "gsm-launcher"
};

fn main() -> ExitCode {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let result = runtime
        .map_err(|error| error.to_string())
        .and_then(|runtime| runtime.block_on(run()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            daemon_log::error(&message);
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let variable = |name: &str| env::var_os(name);
    let failed = |action: &'static str| {
        move |error: io::Error| format!("the daemon cannot {action}: {error}")
    };
    let address = Address::of_user(variable).map_err(failed("find its address"))?;
    // Only one daemon of a user can continue after this line. Thus, no other daemon uses the directories.
    let listener = Listener::bind(&address).map_err(|error| {
        if error.kind() == io::ErrorKind::AddrInUse {
            "a daemon already operates".to_owned()
        } else {
            failed("wait for its clients")(error)
        }
    })?;
    let directories = Directories::from_environment(variable)?;
    directories
        .prepare()
        .map_err(failed("use its private directory"))?;
    daemon_log::open(directories.state()).map_err(failed("write its log"))?;
    daemon_log::info(&format!("the daemon {} starts", env!("CARGO_PKG_VERSION")));

    let program = env::current_exe().map_err(failed("find its program"))?;
    let environment = Environment {
        config: ConfigDirectories::from_environment(variable)?,
        directories,
        computer: Computer::new(variable).map_err(|error| error.to_string())?,
        launcher: program.with_file_name(LAUNCHER),
        address,
    };
    let games = gsm_games::definitions().map_err(|error| error.to_string())?;
    let (inputs, received) = mpsc::channel(manager::INPUTS);
    let (end, ended) = oneshot::channel::<()>();
    let clients = tokio::spawn(clients::accept(listener, inputs.clone(), ended));
    tokio::spawn(stop_signal(inputs.clone()));
    Manager::new(environment, games, inputs).run(received).await;
    drop(end);
    // A client that does not read its last messages must not stop the end of the daemon.
    let _ = tokio::time::timeout(LAST_MESSAGES_LIMIT, clients).await;
    daemon_log::info("the daemon stopped");
    Ok(())
}

/// Waits for the signal that stops the daemon.
#[cfg(unix)]
async fn stop_signal(inputs: mpsc::Sender<Input>) {
    use tokio::signal::unix::{SignalKind, signal};

    let signals = [SignalKind::terminate(), SignalKind::interrupt()].map(signal);
    let [Ok(mut terminate), Ok(mut interrupt)] = signals else {
        daemon_log::error("the daemon cannot receive signals");
        return;
    };
    loop {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        let _ = inputs.send(Input::Stop).await;
    }
}

/// Waits for the signal that stops the daemon.
#[cfg(windows)]
async fn stop_signal(inputs: mpsc::Sender<Input>) {
    match tokio::signal::windows::ctrl_c() {
        Ok(mut signal) => {
            while signal.recv().await.is_some() {
                let _ = inputs.send(Input::Stop).await;
            }
        }
        Err(error) => daemon_log::error(&format!("the daemon cannot receive signals: {error}")),
    }
}
