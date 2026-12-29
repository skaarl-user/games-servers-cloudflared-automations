use std::{
    ffi::OsStr,
    io,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use tokio::process::Command;

use crate::Error;

/// The time limit of a question to a package manager. `winget` can download its list of packages first.
const QUERY_LIMIT: Duration = Duration::from_mins(2);

/// Starts a program that only gives information, and waits for its output.
pub(crate) async fn query<A: AsRef<OsStr>>(
    program: &Path,
    arguments: impl IntoIterator<Item = A>,
) -> Result<Output, Error> {
    let mut command = command(program, arguments);
    command
        // `pacman` then uses the English names of its fields.
        .env("LC_ALL", "C")
        .kill_on_drop(true);
    let output = tokio::time::timeout(QUERY_LIMIT, command.output());
    match output.await {
        Ok(output) => output,
        Err(_) => Err(io::ErrorKind::TimedOut.into()),
    }
    .map_err(|source| failed(program, source))
}

/// Starts an installation and waits for its end. The result is the exit code.
///
/// There is no time limit, because the user must approve the installation.
/// The installation continues if the software stops.
pub(crate) async fn install<A: AsRef<OsStr>>(
    program: &Path,
    arguments: impl IntoIterator<Item = A>,
) -> Result<u32, Error> {
    let status = command(program, arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|source| failed(program, source))?;
    // Only a Linux program can end without a code.
    let code = status
        .code()
        .ok_or_else(|| failed(program, io::ErrorKind::Interrupted.into()))?;
    Ok(code.cast_unsigned())
}

fn command<A: AsRef<OsStr>>(program: &Path, arguments: impl IntoIterator<Item = A>) -> Command {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null());
    #[cfg(windows)]
    {
        // Without this value, Windows opens a console window for `winget`.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn failed(program: &Path, source: io::Error) -> Error {
    Error::Program {
        program: program.into(),
        source,
    }
}
