//! The launcher. It is the first program in the isolation of a game server (ADR 0011).
//!
//! It examines the isolation, starts the game server, and carries the traffic of the players.
//! When it ends, the operating system stops all programs in the isolation.
#![forbid(unsafe_code)]

use std::{io, process, process::ExitCode, thread};

use gsm_os::launcher::{Console, Ready, Task};

fn main() -> ExitCode {
    let result = Task::read(io::stdin().lock())
        .map_err(|error| {
            io::Error::other(format!("only the daemon can start this program: {error}"))
        })
        .and_then(Task::examine_isolation)
        .and_then(run);
    match result {
        Ok(code) => process::exit(code),
        Err(error) => {
            eprintln!("The launcher stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Operates one game server until it ends. The result is its exit code.
fn run(ready: Ready) -> io::Result<i32> {
    let server = ready.start_server()?;
    let console = server.console();
    thread::spawn(move || {
        console.copy_from(io::stdin().lock());
        // The daemon ended the console, or it stopped. A game server without a daemon is without control.
        stop(&console);
    });
    let console = server.console();
    thread::spawn(move || carry_traffic(&ready, &console));
    server.wait()
}

/// Gives the game server the time to save the world. Then it stops all programs in the isolation.
fn stop(console: &Console) {
    console.stop_server();
    eprintln!("The game server did not stop in its time limit. The launcher stops it.");
    process::exit(1);
}

fn carry_traffic(ready: &Ready, console: &Console) {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .and_then(|runtime| {
            runtime.block_on(async {
                tokio::select! {
                    result = ready.carry_traffic() => result,
                    () = stop_signal() => {
                        let console = console.clone();
                        thread::spawn(move || stop(&console));
                        ready.carry_traffic().await
                    }
                }
            })
        });
    if let Err(error) = result {
        // The daemon closes the console at the same time, so the other thread stops the game server.
        eprintln!("The connection to the daemon ended: {error}");
    }
}

/// Waits for the signal that `systemd` sends to all programs when the computer stops.
///
/// Without this function, the signal stops the launcher first. The game server then cannot save the world.
#[cfg(unix)]
async fn stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    match signal(SignalKind::terminate()) {
        Ok(mut signal) => {
            signal.recv().await;
        }
        Err(error) => {
            eprintln!("The launcher cannot receive the stop signal: {error}");
            std::future::pending::<()>().await;
        }
    }
}

/// On Windows, the end of the daemon stops all programs in the isolation.
#[cfg(not(unix))]
async fn stop_signal() {
    std::future::pending::<()>().await;
}
