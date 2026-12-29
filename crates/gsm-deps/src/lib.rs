//! The installation methods for Java, the XNA Framework, `cloudflared`, and Tailscale (ADR 0007).
//!
//! - [`Computer::find`] finds an installed dependency.
//! - [`Dependencies::methods`] lists the installation methods that this computer has. The user selects one.
//! - [`Dependencies::install`] starts the selected method. The same method also updates the dependency.
//!
//! Rules:
//!
//! - The software never installs a package manager.
//! - A [`Permitted`] value is necessary for each request and each installation.
//!   It does not exist for an add-on that the user did not select.
//! - The software starts a downloaded installer only after the check of the published checksum. There is no bypass.
//! - The software never accepts a license for the user, and it never has administrator rights.
//!   Windows Installer asks the user for these rights.
//!
//! The functions need a `tokio` runtime with its network, process, and time functions.
#![forbid(unsafe_code)]

mod computer;
mod error;
#[cfg(all(windows, feature = "installation-test"))]
#[cfg(test)]
mod installation_test;
mod methods;
mod packages;
mod pacman;
mod process;
mod publisher;
#[cfg(test)]
mod tests;
mod windows_installer;
mod winget;

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gsm_core::{config::AddOn, dependency::Dependency};
use gsm_net::{HttpClient, Progress};
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
    task::JoinError,
};

use computer::System;
use methods::{DOWNLOAD, PACMAN, WINGET};

pub use computer::Computer;
pub use error::{Error, Failure};
pub use methods::Methods;

/// A dependency that the software can install with the present selection of add-ons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permitted(Dependency);

impl Permitted {
    /// Compares a dependency with the add-ons that the user selected.
    ///
    /// # Errors
    ///
    /// The dependency is for an add-on that is not selected.
    pub fn new(dependency: Dependency, selected: &BTreeSet<AddOn>) -> Result<Self, Error> {
        match packages::add_on(dependency) {
            Some(add_on) if !selected.contains(&add_on) => {
                Err(Error::NotSelected(packages::name(dependency)))
            }
            _ => Ok(Self(dependency)),
        }
    }
}

/// Lists and starts the installation methods.
#[derive(Debug)]
pub struct Dependencies {
    computer: Computer,
    http: HttpClient,
    /// Our directory for a downloaded installer. The software deletes it before and after each use.
    directory: PathBuf,
    /// Windows can do only one installation at a time.
    installation: Arc<Mutex<()>>,
}

impl Dependencies {
    /// `private_directory` is a directory for the private files of the software.
    /// This crate uses and deletes only the directory `dependency-installer` in it.
    #[must_use]
    pub fn new(computer: Computer, http: HttpClient, private_directory: &Path) -> Self {
        Self {
            computer,
            http,
            directory: private_directory.join("dependency-installer"),
            installation: Arc::default(),
        }
    }

    /// Lists the installation methods that this computer has, with the version that each one installs now.
    ///
    /// The two lists are empty if this computer has no package manager that the software knows.
    ///
    /// # Errors
    ///
    /// The dependency is not necessary on this operating system, or the software cannot search for `pacman`.
    pub async fn methods(&self, permitted: Permitted) -> Result<Methods, Error> {
        let Permitted(dependency) = permitted;
        match &self.computer.0 {
            System::Windows { user_data, .. } => {
                let package = packages::windows(dependency);
                let winget = async {
                    let program = winget::find(user_data)?;
                    let version = winget::newest(&program, &package).await;
                    Some(version.map(|version| methods::winget(&package, version)))
                };
                let download = async {
                    let installer =
                        publisher::newest(&self.http, &package.source, package.publisher).await?;
                    Ok(methods::download(&package, installer))
                };
                let (winget, download) = tokio::join!(winget, download);
                Ok(Methods::new(winget.into_iter().chain([download])))
            }
            System::Linux { root } => {
                let package = packages::arch(dependency)
                    .ok_or_else(|| Error::NotNecessary(packages::name(dependency)))?;
                let Some(program) = pacman::find(root)? else {
                    return Ok(Methods::default());
                };
                let version = pacman::newest(&program, &package).await;
                Ok(Methods::new([
                    version.map(|version| methods::pacman(&package, version))
                ]))
            }
        }
    }

    /// Installs or updates a dependency with the method that the user selected, and waits for the end.
    /// The result is the path from [`Computer::find`].
    ///
    /// - `method` is the `id` of an available method.
    /// - `on_progress` gets the progress of the method `download`. The method `winget` shows no progress.
    /// - Windows asks the user for administrator rights. If our software is in the background,
    ///   this question can be only an icon in the taskbar. Tell the user this before the start.
    /// - Before an update, stop all game servers and add-ons that use the dependency.
    ///   If not, Windows Installer offers to stop them, and a game server can then lose its world.
    /// - If you drop the future during the download, the installation stops. Later, the installation continues,
    ///   because our software cannot safely stop an installer.
    ///
    /// # Errors
    ///
    /// The installation failed, or the user stopped it. The error tells the user what to do.
    pub async fn install(
        &self,
        permitted: Permitted,
        method: &str,
        on_progress: impl FnMut(Progress) + Send,
    ) -> Result<PathBuf, Error> {
        let Permitted(dependency) = permitted;
        let guard = Arc::clone(&self.installation)
            .try_lock_owned()
            .map_err(|_| Error::InProgress)?;
        let unknown = || Error::UnknownMethod(method.to_owned());
        match (&self.computer.0, method) {
            (System::Windows { user_data, .. }, WINGET) => {
                let program = winget::find(user_data).ok_or_else(unknown)?;
                let package = packages::windows(dependency);
                to_the_end(
                    guard,
                    async move { winget::install(&program, &package).await },
                )
                .await?;
            }
            (System::Windows { windows, .. }, DOWNLOAD) => {
                let package = packages::windows(dependency);
                let installer =
                    publisher::newest(&self.http, &package.source, package.publisher).await?;
                prepare(&self.directory).map_err(file_error(&self.directory))?;
                let file = self.directory.join(&installer.file_name);
                let download = installer.download;
                self.http.download(&download, &file, on_progress).await?;
                let (windows, directory) = (windows.clone(), self.directory.clone());
                to_the_end(guard, async move {
                    let result =
                        windows_installer::install(&windows, &file, download.checksum, &package)
                            .await;
                    // After a failure, the files stay until the next installation. They are private.
                    let _ = fs::remove_dir_all(directory);
                    result
                })
                .await?;
            }
            (System::Linux { root }, PACMAN) => {
                pacman::find(root)?.ok_or_else(unknown)?;
                return Err(match packages::arch(dependency) {
                    Some(package) => Error::StartedByUser(pacman::command(&package)),
                    None => Error::NotNecessary(packages::name(dependency)),
                });
            }
            _ => return Err(unknown()),
        }
        self.computer
            .find(dependency)?
            .ok_or_else(|| Error::NotFound(packages::name(dependency)))
    }
}

/// Does the work to its end, also if the caller does not wait for the result.
async fn to_the_end(
    guard: OwnedMutexGuard<()>,
    work: impl Future<Output = Result<(), Error>> + Send + 'static,
) -> Result<(), Error> {
    let task = tokio::spawn(async move {
        let result = work.await;
        drop(guard);
        result
    });
    joined(task.await)
}

/// The result of a task. The software does not cancel its tasks. Thus, only a panic can stop them.
fn joined<T>(result: Result<T, JoinError>) -> T {
    result.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

/// Makes our empty private directory.
fn prepare(directory: &Path) -> io::Result<()> {
    match fs::remove_dir_all(directory) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => gsm_os::private::create_directory(directory),
    }
}

fn file_error(path: &Path) -> impl FnOnce(io::Error) -> Error {
    move |source| Error::File {
        path: path.into(),
        source,
    }
}
