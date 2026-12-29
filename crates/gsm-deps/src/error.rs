use std::{io, path::PathBuf};

use gsm_net::ChecksumMismatch;

/// The software cannot find or install a dependency.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The dependency is for an add-on that the user did not select.
    #[error("the software does not install {0}, because its add-on is not selected")]
    NotSelected(String),
    /// The dependency is not necessary on this operating system.
    #[error("{0} is not necessary on this computer")]
    NotNecessary(String),
    /// This computer does not have the installation method.
    #[error("the installation method `{0}` is not available on this computer")]
    UnknownMethod(String),
    /// The software does not start this method itself.
    #[error("the software does not start this installation. Type this command in a terminal: {0}")]
    StartedByUser(String),
    /// The software already installs a dependency.
    #[error("a different installation is in progress. Wait for its end, and then try again")]
    InProgress,
    /// Windows did not supply a directory.
    #[error("the environment variable `{0}` does not contain an absolute path")]
    NoDirectory(&'static str),
    /// A request or a download failed.
    #[error(transparent)]
    Network(#[from] gsm_net::Error),
    /// The publisher sent data that the software does not understand or permit.
    #[error("the software cannot use the data from {publisher}: {problem}")]
    Answer {
        /// The publisher.
        publisher: &'static str,
        /// The cause.
        problem: String,
    },
    /// The package manager does not have the package.
    #[error("`{program}` does not find the package `{package}`. {advice}")]
    NoPackage {
        /// The package manager.
        program: &'static str,
        /// The package.
        package: String,
        /// The action that can correct the problem.
        advice: &'static str,
    },
    /// The software cannot start a program of the operating system, or cannot read its answer.
    #[error("the software cannot use `{}`: {source}", program.display())]
    Program {
        /// The program.
        program: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
    /// A file on this computer caused an error.
    #[error("the software cannot use `{}`: {source}", path.display())]
    File {
        /// The file or the directory.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
    /// The installer changed after the download. The software did not start it.
    #[error("the software did not start the installer, because {0}")]
    Changed(#[from] ChecksumMismatch),
    /// The installation ended with a failure.
    #[error(transparent)]
    Installation(#[from] Failure),
    /// The installation ended without a failure, but the dependency is not at its location.
    #[error(
        "the installation of {0} ended, but the software does not find the program. \
         Restart the computer. If this does not help, select a different installation method"
    )]
    NotFound(String),
}

/// The cause of a failed installation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Failure {
    /// The user did not approve the installation, or stopped it.
    #[error("the installation stopped, because a person canceled it or did not approve it")]
    Canceled,
    /// Windows can do only one installation at a time.
    #[error("Windows does a different installation now. Wait for its end, and then try again")]
    Busy,
    /// A rule of the computer does not permit the installation.
    #[error("a policy of this computer does not permit the installation")]
    Policy,
    /// `winget` downloaded a file that is not the file of the publisher. It did not start the file.
    #[error("`winget` stopped, because the checksum of the installer is not correct")]
    Checksum,
    /// The program could not get its data from the internet.
    #[error("`winget` could not download its data. Examine the internet connection")]
    Download,
    /// A different failure.
    #[error("`{program}` failed with the code {code}")]
    Code {
        /// The program that reported the failure.
        program: &'static str,
        /// The number in the form that the documentation of the program uses.
        code: String,
    },
}
