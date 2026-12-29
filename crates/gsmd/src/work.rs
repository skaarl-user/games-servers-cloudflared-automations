//! The work with the files of one game server. The server does not operate during this work.

use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gsm_core::{
    config::{Dns, Server, ServerName},
    game::{AccessControl, GameDefinition, Platform, Version},
    server::Selection,
};
use gsm_deps::Computer;
use gsm_games::{Backups, InstalledFiles, Progress, Release, Sources};
use gsm_net::HttpClient;
use gsm_os::{isolation, server_directory::ServerDirectory};
use tokio::sync::mpsc;

use crate::{directories::Directories, manager::Input, records::Records};

/// The operating system of this computer.
pub(crate) const PLATFORM: Platform = if cfg!(windows) {
    Platform::Windows
} else {
    Platform::Linux
};
/// The time between two progress messages.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// One game server, and the parts of the daemon that its work needs.
#[derive(Debug, Clone)]
pub(crate) struct Work {
    pub(crate) name: ServerName,
    pub(crate) game: GameDefinition,
    pub(crate) config: Server,
    pub(crate) installed: Option<InstalledFiles>,
    pub(crate) directories: Directories,
    pub(crate) computer: Computer,
    pub(crate) dns: Dns,
    pub(crate) inputs: mpsc::Sender<Input>,
}

/// The result of correct work.
#[derive(Debug, Default)]
pub(crate) struct Done {
    /// The server files, if they are new.
    pub(crate) installed: Option<InstalledFiles>,
    /// More information for the user.
    pub(crate) notice: Option<String>,
}

impl Done {
    fn with_notice(notice: String) -> Self {
        Self {
            notice: Some(notice),
            installed: None,
        }
    }
}

impl Work {
    /// Gets and verifies the server files of a new server.
    pub(crate) async fn install(self, selection: Selection) -> Result<Done, String> {
        let sources = self.sources()?;
        let release = self.find(&sources, &selection).await?;
        let work = self.clone();
        blocking(move || work.create_directory()).await?;
        self.replace_files(&sources, &release).await
    }

    /// Makes a backup, and then replaces the server files.
    pub(crate) async fn update(self, selection: Selection) -> Result<Done, String> {
        let sources = self.sources()?;
        // A problem with the source must not cost the oldest backup.
        let release = self.find(&sources, &selection).await?;
        let version = release.version().clone();
        let work = self.clone();
        let is_necessary = blocking(move || {
            let directory = work.directory()?;
            let Some(installed) = &work.installed else {
                return Ok(true);
            };
            if installed.version() > &version {
                return Err(gsm_games::Error::OlderVersion {
                    installed: installed.version().clone(),
                    selected: version,
                }
                .to_string());
            }
            if installed.version() == &version && installed.verify(&directory).is_ok() {
                return Ok(false);
            }
            work.create_backup(&directory, installed.version())?;
            Ok(true)
        });
        if is_necessary.await? {
            self.replace_files(&sources, &release).await
        } else {
            Ok(Done::with_notice(format!(
                "the server already has the version {}, and its files are correct",
                release.version()
            )))
        }
    }

    /// Copies the worlds into a backup.
    pub(crate) async fn back_up(self) -> Result<Done, String> {
        blocking(move || {
            let directory = self.directory()?;
            let version = self.installed_version()?;
            let notice = self.create_backup(&directory, version)?;
            Ok(Done::with_notice(notice))
        })
        .await
    }

    /// Replaces the worlds with the worlds of a backup.
    pub(crate) async fn restore(self, number: u64) -> Result<Done, String> {
        blocking(move || {
            let directory = self.directory()?;
            let version = self.installed_version()?;
            let backups = self.backups();
            let backup = backups
                .list()
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|backup| backup_number(backup.time()) == number)
                .ok_or_else(|| format!("the server has no backup with the number {number}"))?;
            let replaced = backups
                .restore(&backup, &directory, &self.game, version, &mut |_| ())
                .map_err(|error| error.to_string())?;
            Ok(Done {
                installed: None,
                notice: replaced.map(|name| {
                    let path = self.directories.server(&self.name).join(name);
                    format!(
                        "the world before the restoration is in `{}`",
                        path.display()
                    )
                }),
            })
        })
        .await
    }

    /// Deletes the server and its worlds. The backups stay, because the user can remove a server by mistake.
    pub(crate) async fn remove(self) -> Result<Done, String> {
        blocking(move || {
            let directory = self.directories.server(&self.name);
            let failed = |path: &Path| {
                let path = path.display().to_string();
                move |error: io::Error| format!("the software cannot delete `{path}`: {error}")
            };
            match ServerDirectory::open(&directory) {
                Ok(directory) => self.require_no_process(&directory)?,
                // The software did not install the server, or an earlier removal was not complete.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(failed(&directory)(error)),
            }
            let backups = self.directories.backups(&self.name);
            let kept = backups.with_file_name(format!(
                "{}-removed-{}",
                self.name.as_str(),
                backup_number(SystemTime::now())
            ));
            let notice = match fs::rename(&backups, &kept) {
                Ok(()) => Some(format!("the backups stay in `{}`", kept.display())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(failed(&backups)(error)),
            };
            // This function does not follow a link, so a hacked game server cannot delete a file of the user.
            match fs::remove_dir_all(&directory) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(&directory)(error));
                }
                _ => {}
            }
            isolation::remove_identity(&self.name).map_err(|error| {
                format!("the software cannot delete the identity of the server: {error}")
            })?;
            let records = self.directories.records(&self.name);
            self.records().remove().map_err(failed(&records))?;
            Ok(Done {
                installed: None,
                notice,
            })
        })
        .await
    }

    pub(crate) fn records(&self) -> Records {
        Records::new(self.directories.records(&self.name))
    }

    /// Opens the directory of the server, and makes sure that no game server uses it.
    pub(crate) fn directory(&self) -> Result<ServerDirectory, String> {
        let path = self.directories.server(&self.name);
        let directory = ServerDirectory::open(&path)
            .map_err(|error| format!("the software cannot use `{}`: {error}", path.display()))?;
        self.require_no_process(&directory)?;
        Ok(directory)
    }

    fn require_no_process(&self, directory: &ServerDirectory) -> Result<(), String> {
        match isolation::is_in_use(directory) {
            Ok(false) => Ok(()),
            Ok(true) => Err(isolation::StartError::InUse.to_string()),
            Err(error) => {
                let name = self.name.as_str();
                Err(format!(
                    "the software cannot examine if the server `{name}` operates: {error}"
                ))
            }
        }
    }

    fn sources(&self) -> Result<Sources, String> {
        let client = HttpClient::new(self.dns).map_err(|error| error.to_string())?;
        Ok(Sources::new(client, self.directories.downloads()))
    }

    fn backups(&self) -> Backups {
        Backups::new(self.directories.backups(&self.name))
    }

    /// Finds the files that the user selected.
    async fn find(&self, sources: &Sources, selection: &Selection) -> Result<Release, String> {
        let release = sources
            .find(&self.game, PLATFORM, selection.version.as_ref())
            .await
            .map_err(|error| error.to_string())?;
        let version = release.version();
        if self.game.access_of(version) == AccessControl::UncheckedAllowlist
            && !selection.accepts_unchecked_players
        {
            return Err(format!(
                "the version {version} cannot examine the accounts of the players. \
                 A person who knows a name in the list of players can use this name. \
                 The software installs it only if you accept this risk"
            ));
        }
        Ok(release)
    }

    fn create_directory(&self) -> Result<(), String> {
        let path = self.directories.server(&self.name);
        match isolation::create_server_directory(&path, &self.name) {
            // An earlier installation or removal was not complete. The files in the directory can stay.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                self.directory().map(drop)
            }
            result => result
                .map_err(|error| format!("the software cannot make `{}`: {error}", path.display())),
        }
    }

    async fn replace_files(&self, sources: &Sources, release: &Release) -> Result<Done, String> {
        let directory = self.directories.server(&self.name);
        let installed = sources
            .install(
                release,
                &directory,
                self.installed.as_ref(),
                self.progress(),
            )
            .await
            .map_err(|error| error.to_string())?;
        let records = self.records();
        blocking(move || {
            records.set_installed(&installed)?;
            Ok(Done {
                installed: Some(installed),
                notice: None,
            })
        })
        .await
    }

    /// Makes a backup, and describes it for the user.
    fn create_backup(
        &self,
        directory: &ServerDirectory,
        version: &Version,
    ) -> Result<String, String> {
        let backup = self
            .backups()
            .create(directory, &self.game, version, &mut |_| ())
            .map_err(|error| error.to_string())?;
        Ok(backup.map_or_else(
            || "the server has no world at this time, so there is no backup".to_owned(),
            |backup| format!("the backup is in `{}`", backup.path().display()),
        ))
    }

    fn installed_version(&self) -> Result<&Version, String> {
        self.installed
            .as_ref()
            .map(InstalledFiles::version)
            .ok_or_else(|| "the server is not installed".to_owned())
    }

    /// Sends the progress to the clients, but not each small step.
    fn progress(&self) -> impl FnMut(Progress) + Send + 'static {
        let (server, inputs) = (self.name.clone(), self.inputs.clone());
        let mut last: Option<Instant> = None;
        move |progress| {
            let is_end = progress.total == Some(progress.done);
            if is_end || last.is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL) {
                last = Some(Instant::now());
                // The next message replaces a message that does not fit into the queue.
                let _ = inputs.try_send(Input::Progress {
                    server: server.clone(),
                    progress,
                });
            }
        }
    }
}

/// The number of a backup: its time in milliseconds after 1970.
pub(crate) fn backup_number(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .unwrap_or(0)
}

/// Does work with files on a different thread, because it would stop the other tasks of the daemon.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    // The only possible error is a defect of the software.
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(format!("the software has a defect: {error}")))
}
