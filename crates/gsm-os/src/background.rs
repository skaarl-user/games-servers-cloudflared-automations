//! The start of the daemon by a client.

use std::{io, path::Path};

/// Starts a program that continues after the end of this program. It has no window, no input, and no output.
///
/// The new program gets no open files of this program. Without this rule, a shell on Windows that reads the output
/// of a client would wait until the daemon ends.
///
/// # Errors
///
/// Returns the error of the operating system.
#[cfg(target_os = "linux")]
pub fn start(program: &Path) -> io::Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };

    // A terminal sends its signals only to its own process group, for example after Ctrl+C.
    Command::new(program)
        .current_dir("/")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Starts a program that continues after the end of this program. It has no window, no input, and no output.
///
/// The new program gets no open files of this program. Without this rule, a shell on Windows that reads the output
/// of a client would wait until the daemon ends.
///
/// # Errors
///
/// Returns the error of the operating system.
#[cfg(windows)]
pub fn start(program: &Path) -> io::Result<()> {
    use std::fs::File;

    use crate::system::{Kind, Program};

    let directory = program.parent().ok_or(io::ErrorKind::InvalidInput)?;
    Program {
        path: program,
        arguments: &[],
        directory,
        input: File::open("NUL")?.into(),
        output: File::options().write(true).open("NUL")?.into(),
        kind: Kind::Daemon,
    }
    .start()
    .map(drop)
}
