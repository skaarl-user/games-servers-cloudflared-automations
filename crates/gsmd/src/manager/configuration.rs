//! The functions of the manager for the configuration, the games, and the dependencies.

use gsm_core::{
    config::{ClientValue, Config, GameId, Resolved, ServerName},
    dependency::Dependency,
    game::GameDefinition,
    message::{Event, Reply, VersionSummary},
};
use gsm_deps::{Dependencies, Permitted};
use gsm_games::{InstalledFiles, Sources};
use gsm_net::HttpClient;

use super::{Input, Later, ManagedServer, Manager};
use crate::daemon_log;

impl Manager {
    /// Reads the configuration again, and adds or removes the servers that changed in the files.
    pub(super) fn reload(&mut self) -> Result<Resolved, String> {
        let resolved = self.environment.config.load(&self.games)?;
        self.apply(resolved.config())?;
        Ok(resolved)
    }

    pub(super) fn apply(&mut self, config: &Config) -> Result<(), String> {
        daemon_log::set_level(config.daemon.log_level);
        for (name, server) in &config.servers {
            if let Some(managed) = self.servers.get_mut(name) {
                managed.config = server.clone();
            } else {
                let managed = ManagedServer::load(server.clone(), &self.records(name))?;
                self.servers.insert(name.clone(), managed);
                self.changed(name);
            }
        }
        // A server that operates stays until its end. The next call then removes it.
        let is_removed = |(name, server): &(&ServerName, &ManagedServer)| {
            !config.servers.contains_key(*name) && !server.is_busy()
        };
        let removed = self.servers.iter().filter(is_removed);
        let removed: Vec<_> = removed.map(|(name, _)| name.clone()).collect();
        for name in removed {
            self.servers.remove(&name);
            self.clients.send(Event::ServerRemoved { server: name });
        }
        self.config = Some(config.clone());
        Ok(())
    }

    /// Changes one value in the file of the clients.
    pub(super) fn change_config(
        &mut self,
        key: &str,
        change: impl FnOnce(&ClientValue, &str) -> Result<String, String>,
    ) -> Result<(), String> {
        self.require_same_game(key)?;
        let place = ClientValue::find(key)?;
        let resolved =
            self.environment
                .config
                .change(place.relative_path(), &self.games, |text| {
                    change(&place, text)
                })?;
        self.apply(resolved.config())?;
        let names: Vec<_> = self.servers.keys().cloned().collect();
        for name in names {
            // The summary contains the port and the access.
            self.changed(&name);
        }
        Ok(())
    }

    /// Refuses a different game for a server that has files.
    pub(super) fn require_same_game(&self, key: &str) -> Result<(), String> {
        let is_game_of = |(name, server): (&ServerName, &ManagedServer)| {
            key == format!("servers.{}.game", name.as_str())
                && (server.installed.is_some() || server.is_busy())
        };
        if self.servers.iter().any(is_game_of) {
            Err("the game of an installed server cannot change. Make a new server".to_owned())
        } else {
            Ok(())
        }
    }

    pub(super) fn create(&mut self, name: &ServerName, game: &GameId) -> Result<(), String> {
        self.reload()?;
        let server = name.as_str();
        if self.servers.contains_key(name) {
            return Err(format!(
                "a server with the name `{server}` exists. Use a different name"
            ));
        }
        let directory = self.environment.directories.server(name);
        if directory.exists() {
            return Err(format!(
                "the directory `{}` exists, but no server uses it. Use a different name, or move the directory",
                directory.display()
            ));
        }
        let game = self.game(game)?;
        let normal_port = game.player_port().default;
        let used = self.servers.values().map(|server| server.config.port);
        let port = normal_port
            .first_free(&used.collect())
            .ok_or("there is no free port for a new server")?;
        let id = game.id.as_str().to_owned();
        let place = |value: &str| ClientValue::find(&format!("servers.{server}.{value}"));
        let (game, port_place) = (place("game")?, place("port")?);
        let resolved = self.environment.config.change(
            &ClientValue::server_file(name),
            &self.games,
            |text| {
                let text = game.set(text, &id.into())?;
                if port == normal_port {
                    Ok(text)
                } else {
                    port_place.set(&text, &i64::from(port.get()).into())
                }
            },
        )?;
        self.apply(resolved.config())
    }

    pub(super) fn game(&self, id: &GameId) -> Result<&GameDefinition, String> {
        let mut games = self.games.iter();
        games
            .find(|game| game.id == *id)
            .ok_or_else(|| format!("the software does not know the game `{}`", id.as_str()))
    }

    pub(super) fn list_versions(&mut self, game: &GameId, later: Later) -> Result<(), String> {
        let game = self.game(game)?.clone();
        let downloads = self.environment.directories.downloads();
        let sources = Sources::new(self.http_client()?, downloads);
        later.send(async move {
            let versions = sources.versions(&game).await;
            let versions = versions.map_err(|error| error.to_string())?.into_iter();
            let summary = |version| VersionSummary {
                access_control: game.access_of(&version),
                version,
            };
            Ok(Reply::Versions(versions.map(summary).collect()))
        });
        Ok(())
    }

    pub(super) fn http_client(&mut self) -> Result<HttpClient, String> {
        let dns = self.reload()?.config().network.dns;
        HttpClient::new(dns).map_err(|error| error.to_string())
    }

    pub(super) fn dependencies(
        &mut self,
        dependency: Dependency,
    ) -> Result<(Permitted, Dependencies), String> {
        let http = self.http_client()?;
        let selected = self.config.as_ref().map(|config| &config.addons.selected);
        let selected = selected.cloned().unwrap_or_default();
        let permitted = Permitted::new(dependency, &selected).map_err(|error| error.to_string())?;
        let environment = &self.environment;
        let state = environment.directories.state();
        let dependencies = Dependencies::new(environment.computer.clone(), http, state);
        Ok((permitted, dependencies))
    }

    pub(super) fn list_installation_methods(
        &mut self,
        dependency: Dependency,
        later: Later,
    ) -> Result<(), String> {
        let (permitted, dependencies) = self.dependencies(dependency)?;
        later.send(async move {
            let methods = dependencies.methods(permitted).await;
            let methods = methods.map_err(|error| error.to_string())?;
            Ok(Reply::InstallationMethods {
                methods: methods.available,
                problems: methods.problems.iter().map(ToString::to_string).collect(),
            })
        });
        Ok(())
    }

    pub(super) fn install_dependency(
        &mut self,
        dependency: Dependency,
        method: String,
    ) -> Result<(), String> {
        if let Some(active) = self.installation {
            return Err(format!(
                "the software installs {active} at this time. Wait for the end of this installation"
            ));
        }
        // An installer can stop the programs that use the old files. A server would then lose its world.
        let uses = |server: &&ManagedServer| {
            server.is_busy()
                && server
                    .installed
                    .as_ref()
                    .and_then(InstalledFiles::dependency)
                    == Some(dependency)
        };
        if self.servers.values().any(|server| uses(&server)) {
            return Err(format!(
                "a server uses {dependency} at this time. Stop this server first"
            ));
        }
        let (permitted, dependencies) = self.dependencies(dependency)?;
        self.installation = Some(dependency);
        daemon_log::info(&format!("the software installs {dependency}"));
        let inputs = self.inputs.clone();
        tokio::spawn(async move {
            let result = dependencies.install(permitted, &method, |_| ()).await;
            let result = result.map(drop).map_err(|error| error.to_string());
            let _ = inputs
                .send(Input::InstallationEnded { dependency, result })
                .await;
        });
        Ok(())
    }
}
