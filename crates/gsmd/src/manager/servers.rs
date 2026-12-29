//! The functions of the manager for the game servers.

use gsm_core::{
    config::ServerName,
    dependency::Dependency,
    game::{AccessControl, GameDefinition},
    message::{BackupSummary, Event, Reply, ServerSummary},
    server::{self, Action, Status, step},
    text::LogLine,
};
use gsm_games::{Backups, InstalledFiles};

use super::{Input, Later, ManagedServer, Manager};
use crate::{
    daemon_log,
    records::Records,
    running::{self, Controls},
    work::{Done, Work, backup_number, blocking},
};

impl Manager {
    pub(super) fn server(&self, name: &ServerName) -> Result<&ManagedServer, String> {
        self.servers
            .get(name)
            .ok_or_else(|| format!("there is no server with the name `{}`", name.as_str()))
    }

    pub(super) fn records(&self, name: &ServerName) -> Records {
        Records::new(self.environment.directories.records(name))
    }

    pub(super) fn game_of(&self, server: &ManagedServer) -> Result<&GameDefinition, String> {
        self.game(&server.config.game)
    }

    /// The data of a server for the clients.
    pub(super) fn summary(&self, name: &ServerName) -> Option<ServerSummary> {
        let server = self.servers.get(name)?;
        let game = self.game_of(server).ok()?;
        let installed = server.installed.as_ref();
        let version = installed.map(|installed| installed.version().clone());
        let is_missing = |dependency: &Dependency| {
            // The start examines this again, and it shows an error of the search.
            matches!(self.environment.computer.find(*dependency), Ok(None))
        };
        Some(ServerSummary {
            server: name.clone(),
            game: server.config.game.clone(),
            status: server.state.status(),
            access_control: version.as_ref().map(|version| game.access_of(version)),
            version,
            access: server.config.access,
            port: server.config.port,
            missing_agreement: game
                .agreement
                .clone()
                .filter(|agreement| server.accepted_agreement.as_ref() != Some(&agreement.url)),
            missing_dependency: installed
                .and_then(InstalledFiles::dependency)
                .filter(is_missing),
        })
    }

    /// Tells the clients the new data of a server.
    pub(super) fn changed(&mut self, name: &ServerName) {
        if let Some(summary) = self.summary(name) {
            self.clients.send(Event::ServerChanged(summary));
        }
    }

    pub(super) fn notice(&mut self, server: ServerName, message: String) {
        self.clients.send(Event::ServerNotice { server, message });
    }

    pub(super) fn problem(&mut self, server: &ServerName, message: String) {
        daemon_log::warn(&format!("{}: {message}", server.as_str()));
        self.clients.send(Event::ServerProblem {
            server: server.clone(),
            message,
        });
    }

    pub(super) fn add_lines(&mut self, name: &ServerName, lines: Vec<LogLine>) {
        let Some(server) = self.servers.get_mut(name) else {
            return;
        };
        if let Err(error) = server.log.add(&lines) {
            daemon_log::warn(&format!(
                "the log of `{}` is not complete: {error}",
                name.as_str()
            ));
        }
        for line in lines {
            let server = name.clone();
            self.clients.send(Event::LogLine { server, line });
        }
    }

    /// Does the request of a user for a server.
    pub(super) fn request(
        &mut self,
        name: &ServerName,
        request: server::Request,
    ) -> Result<(), String> {
        self.server(name)?;
        self.send(name, server::Event::Request(request))
    }

    /// Does a request that is not permitted before the user accepted the agreement of the game.
    pub(super) fn request_with_agreement(
        &mut self,
        name: &ServerName,
        request: server::Request,
    ) -> Result<(), String> {
        // The user can change the files of the configuration at each time.
        self.reload()?;
        self.require_agreement(name)?;
        self.request(name, request)
    }

    pub(super) fn list_backups(&self, name: &ServerName, later: Later) -> Result<(), String> {
        self.server(name)?;
        let backups = Backups::new(self.environment.directories.backups(name));
        later.send(blocking(move || {
            let backups = backups.list().map_err(|error| error.to_string())?;
            let summary = |backup: gsm_games::Backup| BackupSummary {
                backup: backup_number(backup.time()),
                version: backup.version().clone(),
                bytes: backup.bytes(),
                path: backup.path().display().to_string(),
            };
            Ok(Reply::Backups(backups.into_iter().map(summary).collect()))
        }));
        Ok(())
    }

    pub(super) fn accept_agreement(&mut self, name: &ServerName, url: &str) -> Result<(), String> {
        self.reload()?;
        let agreement = self.game_of(self.server(name)?)?.agreement.as_ref();
        if agreement.is_none_or(|agreement| agreement.url != url) {
            return Err(format!(
                "`{url}` is not the address of the agreement of this game"
            ));
        }
        let result = self.records(name).set_agreement(url);
        result.map_err(|error| format!("the software cannot write the approval: {error}"))?;
        if let Some(server) = self.servers.get_mut(name) {
            server.accepted_agreement = Some(url.to_owned());
        }
        self.changed(name);
        Ok(())
    }

    pub(super) fn require_agreement(&self, name: &ServerName) -> Result<(), String> {
        let server = self.server(name)?;
        let accepted = server.accepted_agreement.as_ref();
        match &self.game_of(server)?.agreement {
            Some(agreement) if accepted != Some(&agreement.url) => Err(format!(
                "you did not accept the {}. Read it at {}, and accept it first",
                agreement.name, agreement.url
            )),
            _ => Ok(()),
        }
    }

    pub(super) fn password(&self, name: &ServerName, is_new: bool) -> Result<Reply, String> {
        let server = self.server(name)?;
        if self.game_of(server)?.access != AccessControl::Password {
            return Err(
                "the servers of this game have no password. They use a list of players".to_owned(),
            );
        }
        let records = self.records(name);
        let password = if is_new {
            records.renew_password()
        } else {
            records.password()
        };
        password
            .map(Reply::Password)
            .map_err(|error| format!("the software cannot use the password file: {error}"))
    }

    /// Does an event that the daemon made. Such an event is always permitted.
    pub(super) fn report(&mut self, name: &ServerName, event: server::Event) {
        if matches!(
            event,
            server::Event::NotStarted { .. } | server::Event::Exited { .. }
        ) && let Some(server) = self.servers.get_mut(name)
        {
            server.controls = None;
        }
        if let Err(error) = self.send(name, event) {
            daemon_log::error(&error);
        }
    }

    pub(super) fn completed(&mut self, name: &ServerName, result: Result<Done, String>) {
        let is_removal = self
            .servers
            .get(name)
            .is_some_and(|server| server.state.status() == Status::Removing);
        let event = match result {
            Ok(done) => {
                if let Some(server) = self.servers.get_mut(name)
                    && done.installed.is_some()
                {
                    server.installed = done.installed;
                }
                if let Some(message) = done.notice {
                    self.notice(name.clone(), message);
                }
                server::Event::Completed
            }
            Err(message) => server::Event::NotCompleted { message },
        };
        let is_removed = is_removal && event == server::Event::Completed;
        self.report(name, event);
        if is_removed {
            self.forget(name);
        } else if is_removal {
            // Some files are possibly missing.
            self.load_again(name);
        }
    }

    /// Removes a server from the configuration, because its files do not exist now.
    pub(super) fn forget(&mut self, name: &ServerName) {
        if let Err(error) = self.environment.config.remove_server(name) {
            self.problem(
                name,
                format!("the software cannot remove the server from the configuration: {error}"),
            );
        }
        self.servers.remove(name);
        let removed = Event::ServerRemoved {
            server: name.clone(),
        };
        self.clients.send(removed);
        // If a file of the user contains the same server, it exists again now.
        if let Err(message) = self.reload() {
            daemon_log::error(&message);
        }
        if self.servers.contains_key(name) {
            let message = "a configuration file that you made contains this server. \
                           Remove the file to remove the server from the list";
            self.notice(name.clone(), message.to_owned());
        }
    }

    pub(super) fn load_again(&mut self, name: &ServerName) {
        let records = self.records(name);
        if let Some(server) = self.servers.get_mut(name) {
            server.installed = records.installed().ok().flatten();
        }
    }

    pub(super) fn time_passed(&mut self) {
        let names: Vec<_> = self.servers.keys().cloned().collect();
        for name in names {
            // The core ignores this event if the time of the server is not over.
            self.report(&name, server::Event::TimePassed);
        }
    }

    /// Stops all servers, and then the daemon.
    pub(super) fn stop(&mut self) {
        if !self.is_stopping {
            daemon_log::info("the daemon stops all servers");
        }
        self.is_stopping = true;
        let names: Vec<_> = self.servers.keys().cloned().collect();
        for name in names {
            // A server that does not operate refuses this request. It does not need a stop.
            let _ = self.send(&name, server::Event::Request(server::Request::Stop));
        }
    }

    /// Gives an event to the core, and does the actions.
    pub(super) fn send(&mut self, name: &ServerName, event: server::Event) -> Result<(), String> {
        let Some(server) = self.servers.get(name) else {
            return Ok(());
        };
        let game = self.game_of(server)?;
        let before = server.state.status();
        let (state, actions) = step(&server.state, event, game, std::time::Instant::now())
            .map_err(|error| error.to_string())?;
        let after = state.status();
        if let Some(server) = self.servers.get_mut(name) {
            server.state = state;
            if matches!(after, Status::Stopping { .. })
                && let Some(controls) = &server.controls
            {
                controls.cancel();
            }
        }
        for action in actions {
            self.act(name, action);
        }
        if before != after {
            daemon_log::info(&format!("{}: {after:?}", name.as_str()));
            if let Status::Failed { failure, .. } = &after {
                // The user can read this later, also after a new start of the daemon.
                self.add_lines(name, vec![format!("[gsm] {failure}").into()]);
            }
            self.changed(name);
        }
        Ok(())
    }

    pub(super) fn act(&mut self, name: &ServerName, action: Action) {
        match action {
            Action::InstallServerFiles(selection) => {
                self.work(name, |work| work.install(selection));
            }
            Action::UpdateServerFiles(selection) => {
                self.work(name, |work| work.update(selection));
            }
            Action::BackUpWorlds => self.work(name, Work::back_up),
            Action::RestoreWorlds(backup) => self.work(name, |work| work.restore(backup)),
            Action::RemoveServer => self.work(name, Work::remove),
            Action::StartServer => self.start(name),
            Action::SendToConsole(line) => {
                let controls = self
                    .servers
                    .get(name)
                    .and_then(|server| server.controls.as_ref());
                if let Some(Err(message)) = controls.map(|controls| controls.send(line)) {
                    self.problem(name, message);
                }
            }
            Action::StopByForce => {
                let controls = self
                    .servers
                    .get(name)
                    .and_then(|server| server.controls.as_ref());
                if let Some(controls) = controls {
                    controls.stop_by_force();
                }
            }
            Action::ReportProblem(message) => self.problem(name, message),
            // The new state shows the question. This version has no add-ons, and it refuses their commands.
            Action::AskToStopByForce | Action::StartAddOns | Action::StopAddOns => {}
        }
    }

    /// Collects the data for the work with one server.
    pub(super) fn prepare(&self, name: &ServerName) -> Result<Work, String> {
        let server = self.server(name)?;
        let config = self.config.as_ref();
        let config = config.ok_or("the configuration is not correct")?;
        Ok(Work {
            name: name.clone(),
            game: self.game_of(server)?.clone(),
            config: server.config.clone(),
            installed: server.installed.clone(),
            directories: self.environment.directories.clone(),
            computer: self.environment.computer.clone(),
            dns: config.network.dns,
            inputs: self.inputs.clone(),
        })
    }

    /// Starts work with the files of a server. The result is a new input.
    pub(super) fn work<F>(&self, name: &ServerName, work: impl FnOnce(Work) -> F)
    where
        F: Future<Output = Result<Done, String>> + Send + 'static,
    {
        let work = self.prepare(name).map(work);
        let (server, inputs) = (name.clone(), self.inputs.clone());
        tokio::spawn(async move {
            let result = match work {
                Ok(work) => work.await,
                Err(message) => Err(message),
            };
            let _ = inputs.send(Input::Completed { server, result }).await;
        });
    }

    pub(super) fn start(&mut self, name: &ServerName) {
        let (controls, commands) = Controls::new();
        let work = self.prepare(name);
        let environment = &self.environment;
        let (launcher, address) = (environment.launcher.clone(), environment.address.clone());
        if let Some(server) = self.servers.get_mut(name) {
            server.controls = Some(controls);
        }
        let (server, inputs) = (name.clone(), self.inputs.clone());
        tokio::spawn(async move {
            let event = match work {
                Ok(work) => running::run(work, launcher, address, commands).await,
                Err(message) => server::Event::NotStarted { message },
            };
            let _ = inputs.send(Input::Server { server, event }).await;
        });
    }
}
