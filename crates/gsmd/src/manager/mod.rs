//! The manager owns the state of all game servers.
//!
//! It receives the messages of the clients and the results of the work one after the other.
//! Thus, no two parts of the daemon can change a server at the same time.

mod configuration;
mod servers;

use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use gsm_core::{
    config::{ClientValue, Config, Server, ServerName},
    dependency::Dependency,
    game::GameDefinition,
    message::{Command, ConfigEntry, Event, GameSummary, Reply, Request},
    server::{self, ServerState, Status},
    text::LogLine,
};
use gsm_deps::Computer;
use gsm_games::{InstalledFiles, Progress};
use gsm_os::local::Address;
use tokio::{sync::mpsc, time::Instant};

use crate::{
    clients::{Client, ClientId, Clients},
    config_files::ConfigDirectories,
    daemon_log,
    directories::Directories,
    records::Records,
    running::Controls,
    server_log::ServerLog,
    work::{Done, PLATFORM},
};

/// The daemon stops after this time without a client, a server, or work.
const IDLE_LIMIT: Duration = Duration::from_secs(10);
/// The number of inputs that can wait for the manager.
pub(crate) const INPUTS: usize = 1024;

/// A message for the manager.
#[derive(Debug)]
pub(crate) enum Input {
    Connected {
        client: ClientId,
        sender: Client,
    },
    Disconnected {
        client: ClientId,
    },
    Request {
        client: ClientId,
        request: Request,
    },
    /// A report about the process of a server.
    Server {
        server: ServerName,
        event: server::Event,
    },
    /// The work with the files of a server ended.
    Completed {
        server: ServerName,
        result: Result<Done, String>,
    },
    Progress {
        server: ServerName,
        progress: Progress,
    },
    Lines {
        server: ServerName,
        lines: Vec<LogLine>,
    },
    Notice {
        server: ServerName,
        message: String,
    },
    InstallationEnded {
        dependency: Dependency,
        result: Result<(), String>,
    },
    /// The operating system or a user stops the daemon.
    Stop,
}

/// The locations and the programs that do not change while the daemon operates.
#[derive(Debug)]
pub(crate) struct Environment {
    pub(crate) config: ConfigDirectories,
    pub(crate) directories: Directories,
    pub(crate) computer: Computer,
    /// The full path of `gsm-launcher`.
    pub(crate) launcher: PathBuf,
    pub(crate) address: Address,
}

/// The state of the daemon.
#[derive(Debug)]
pub(crate) struct Manager {
    environment: Environment,
    games: Vec<GameDefinition>,
    /// The last correct configuration.
    config: Option<Config>,
    servers: BTreeMap<ServerName, ManagedServer>,
    clients: Clients,
    /// The dependency that the software installs now.
    installation: Option<Dependency>,
    inputs: mpsc::Sender<Input>,
    /// The daemon stops as soon as no server operates and no work is active.
    is_stopping: bool,
    idle_since: Option<Instant>,
}

/// One game server.
#[derive(Debug)]
struct ManagedServer {
    config: Server,
    state: ServerState,
    installed: Option<InstalledFiles>,
    accepted_agreement: Option<String>,
    log: ServerLog,
    /// The controls of the process. They exist from the start until the end of the server.
    controls: Option<Controls>,
}

impl ManagedServer {
    fn load(config: Server, records: &Records) -> Result<Self, String> {
        let installed = records.installed().map_err(|error| error.to_string())?;
        let accepted_agreement = records.agreement().map_err(|error| error.to_string())?;
        let log = records.directory().map_err(|error| error.to_string())?;
        Ok(Self {
            config,
            state: if installed.is_some() {
                ServerState::stopped()
            } else {
                ServerState::absent()
            },
            installed,
            accepted_agreement,
            log: ServerLog::open(log.clone()),
            controls: None,
        })
    }

    /// Tells if the server operates, or if the daemon works with its files.
    fn is_busy(&self) -> bool {
        match self.state.status() {
            Status::Absent | Status::Stopped => false,
            Status::Failed { starts_again, .. } => starts_again,
            _ => true,
        }
    }
}

impl Manager {
    pub(crate) fn new(
        environment: Environment,
        games: Vec<GameDefinition>,
        inputs: mpsc::Sender<Input>,
    ) -> Self {
        let mut manager = Self {
            environment,
            games,
            config: None,
            servers: BTreeMap::new(),
            clients: Clients::default(),
            installation: None,
            inputs,
            is_stopping: false,
            idle_since: None,
        };
        if let Err(message) = manager.reload() {
            // Each client gets the same message when it needs the configuration.
            daemon_log::error(&message);
        }
        manager
    }

    /// Operates until a client or the operating system stops the daemon, or until nobody needs it.
    pub(crate) async fn run(mut self, mut inputs: mpsc::Receiver<Input>) {
        loop {
            let is_busy =
                self.installation.is_some() || self.servers.values().any(ManagedServer::is_busy);
            if self.is_stopping && !is_busy {
                return;
            }
            self.idle_since = if is_busy || !self.clients.is_empty() {
                None
            } else {
                self.idle_since.or_else(|| Some(Instant::now()))
            };
            let deadlines = self
                .servers
                .values()
                .filter_map(|server| server.state.deadline());
            let deadline = deadlines.min().map(Instant::from_std);
            let end = self.idle_since.map(|start| start + IDLE_LIMIT);
            tokio::select! {
                input = inputs.recv() => match input {
                    Some(input) => self.handle(input),
                    // The manager has a sender. Thus, this does not occur.
                    None => return,
                },
                () = sleep_until(deadline) => self.time_passed(),
                () = sleep_until(end) => {
                    daemon_log::info("the daemon stops, because nobody uses it");
                    return;
                }
            }
        }
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Connected { client, sender } => {
                daemon_log::debug(&format!("the client {client} connected"));
                self.clients.add(client, sender);
            }
            Input::Disconnected { client } => {
                daemon_log::debug(&format!("the client {client} disconnected"));
                self.clients.remove(client);
            }
            Input::Request { client, request } => {
                let Some(client) = self.clients.get(client).cloned() else {
                    return;
                };
                let id = request.id;
                match self.answer(request, &client) {
                    Ok(Some(reply)) => client.answer(id, Ok(reply)),
                    // A task sends the answer later.
                    Ok(None) => {}
                    Err(message) => client.answer(id, Err(message)),
                }
            }
            Input::Server { server, event } => self.report(&server, event),
            Input::Completed { server, result } => self.completed(&server, result),
            Input::Progress { server, progress } => self.clients.send(Event::Progress {
                server,
                done: progress.done,
                total: progress.total,
            }),
            Input::Lines { server, lines } => self.add_lines(&server, lines),
            Input::Notice { server, message } => self.notice(server, message),
            Input::InstallationEnded { dependency, result } => {
                self.installation = None;
                let problem = result.err();
                self.clients.send(Event::InstallationEnded {
                    dependency,
                    problem,
                });
            }
            Input::Stop => self.stop(),
        }
    }

    /// Does a request. `None` shows that a task sends the answer later.
    fn answer(&mut self, request: Request, client: &Client) -> Result<Option<Reply>, String> {
        if self.is_stopping && !is_permitted_during_stop(&request.command) {
            return Err("the daemon stops. Try again in a short time".to_owned());
        }
        let later = Later {
            client: client.clone(),
            id: request.id,
        };
        match request.command {
            Command::ShowDaemon => {
                return Ok(Some(Reply::Daemon {
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                }));
            }
            Command::StopDaemon => self.stop(),
            Command::ListGames => {
                let is_available = |game: &&GameDefinition| game.start.contains_key(&PLATFORM);
                let games = self.games.iter().filter(is_available);
                return Ok(Some(Reply::Games(games.map(GameSummary::from).collect())));
            }
            Command::ListVersions { game } => {
                self.list_versions(&game, later)?;
                return Ok(None);
            }

            Command::ListServers => {
                // The user must see and stop the servers also when a file of the configuration is not correct.
                let problem = self.reload().err();
                let servers = self.servers.keys().filter_map(|name| self.summary(name));
                let servers = servers.collect();
                return Ok(Some(Reply::Servers { servers, problem }));
            }
            Command::CreateServer { server, game } => self.create(&server, &game)?,
            Command::AcceptAgreement { server, agreement } => {
                self.accept_agreement(&server, &agreement)?;
            }
            Command::InstallServer { server, selection } => {
                self.request_with_agreement(&server, server::Request::Install(selection))?;
            }
            Command::StartServer { server } => {
                self.request_with_agreement(&server, server::Request::Start)?;
            }
            Command::StopServer { server } => self.request(&server, server::Request::Stop)?,
            Command::StopServerByForce { server } => {
                self.request(&server, server::Request::StopByForce)?;
            }
            Command::UpdateServer { server, selection } => {
                self.request_with_agreement(&server, server::Request::Update(selection))?;
            }
            Command::RemoveServer(removal) => {
                self.request(removal.server(), server::Request::Remove)?;
            }
            Command::SendToConsole { server, line } => {
                self.request(&server, server::Request::Console(line))?;
            }
            Command::ReadLog { server } => {
                return Ok(Some(Reply::Log(self.server(&server)?.log.lines())));
            }
            Command::ShowPassword { server } => return self.password(&server, false).map(Some),
            Command::RenewPassword { server } => return self.password(&server, true).map(Some),

            Command::BackUpServer { server } => self.request(&server, server::Request::BackUp)?,
            Command::ListBackups { server } => {
                self.list_backups(&server, later)?;
                return Ok(None);
            }
            Command::RestoreBackup { server, backup } => {
                self.request(&server, server::Request::Restore(backup))?;
            }

            Command::ShowConfig => {
                let resolved = self.reload()?;
                let entries = resolved.entries().iter().map(ConfigEntry::from);
                return Ok(Some(Reply::Config(entries.collect())));
            }
            Command::SetConfigValue { key, value } => {
                self.change_config(&key, |place, text| place.set(text, &value))?;
            }
            Command::ResetConfigValue { key } => {
                self.change_config(&key, ClientValue::reset)?;
            }

            Command::ListInstallationMethods { dependency } => {
                self.list_installation_methods(dependency, later)?;
                return Ok(None);
            }
            Command::StartInstallation { dependency, method } => {
                self.install_dependency(dependency, method)?;
            }

            Command::ListAddOns
            | Command::CompareAddOns { .. }
            | Command::StartAddOn { .. }
            | Command::StopAddOn { .. }
            | Command::ShowPlayerSteps { .. } => {
                return Err("this version of the software has no network add-ons".to_owned());
            }
            Command::ShowUpdateStatus | Command::CheckForUpdate | Command::PrepareUpdate => {
                return Err("this version of the software cannot update itself".to_owned());
            }
        }
        Ok(Some(Reply::Accepted))
    }
}

/// The commands that a client can use while the daemon stops its servers.
fn is_permitted_during_stop(command: &Command) -> bool {
    matches!(
        command,
        Command::ShowDaemon
            | Command::StopDaemon
            | Command::ListServers
            | Command::StopServer { .. }
            | Command::StopServerByForce { .. }
            | Command::SendToConsole { .. }
            | Command::ReadLog { .. }
    )
}

/// Sends an answer after longer work.
struct Later {
    client: Client,
    id: u32,
}

impl Later {
    fn send(self, answer: impl Future<Output = Result<Reply, String>> + Send + 'static) {
        tokio::spawn(async move { self.client.answer(self.id, answer.await) });
    }
}

/// Waits until this time. Without a time, the function never ends.
async fn sleep_until(time: Option<Instant>) {
    match time {
        Some(time) => tokio::time::sleep_until(time).await,
        None => std::future::pending().await,
    }
}
