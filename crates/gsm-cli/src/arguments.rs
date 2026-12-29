//! The commands and the options that the user can type.

use clap::{Args, Parser, Subcommand};
use gsm_core::{
    config::{GameId, ServerName},
    dependency::Dependency,
    game::Version,
};

/// Hosts and manages game servers.
///
/// The first command starts a daemon in the background. The daemon owns the game servers, and they continue when you
/// close this terminal.
#[derive(Debug, Parser)]
#[command(name = "gsm", version)]
pub(crate) struct Arguments {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    #[command(flatten)]
    Work(Work),
    /// Show or stop the daemon.
    #[command(subcommand)]
    Daemon(Daemon),
}

/// The commands that start the daemon if it does not operate.
#[derive(Debug, Subcommand)]
pub(crate) enum Work {
    /// List the games that you can host on this computer.
    Games,
    /// List the versions of a game that you can install.
    Versions {
        /// The identifier of the game, for example `minecraft-java`.
        #[arg(value_parser = game_id)]
        game: GameId,
    },

    /// List your game servers.
    List,
    /// Add a game server to the configuration. This does not install files.
    Create {
        /// The name of the new server, for example `survival`.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// The identifier of the game. Use `gsm games` to see all games.
        #[arg(value_parser = game_id)]
        game: GameId,
    },
    /// Get the server files, and verify them.
    Install {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        #[command(flatten)]
        files: Files,
    },
    /// Start a server, and wait until players can connect.
    Start {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
    },
    /// Save the world, and stop a server.
    Stop {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// If the server does not stop in its time limit, stop it by force. The world can lose its last changes.
        #[arg(long)]
        force: bool,
    },
    /// Make a backup, and then install a newer version. This also corrects changed server files.
    Update {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        #[command(flatten)]
        files: Files,
    },
    /// Delete a server and its worlds. The backups stay on the computer.
    Remove {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// Confirm the removal without a question. The value is the name of the server.
        #[arg(long, value_name = "SERVER")]
        confirm: Option<String>,
    },

    /// Send commands to the console of a server.
    ///
    /// Without a command, this shows the output of the server, and it sends each line that you type.
    Console {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// One command of the game, for example `whitelist add NAME`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Show the newest lines of the log of a server.
    Log {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// Continue to show new lines until you press Ctrl+C.
        #[arg(long, short)]
        follow: bool,
    },
    /// Show the password that the players need.
    Password {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// Make a new password. The server uses it after its next start.
        #[arg(long)]
        new: bool,
    },
    /// Show the settings of a server and their permitted values.
    Settings {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
    },

    /// Make, list, and restore backups of the worlds.
    #[command(subcommand)]
    Backup(Backup),
    /// Show and change the configuration.
    #[command(subcommand)]
    Config(Config),
    /// Install the programs that the game servers need, for example Java.
    #[command(subcommand)]
    Dependency(DependencyCommand),
}

/// The server files that the user wants, and the approvals that they need.
#[derive(Debug, Args)]
pub(crate) struct Files {
    /// The version of the game. Without this option, the software uses the newest version.
    #[arg(long)]
    pub(crate) version: Option<Version>,
    /// Accept the agreement of the game without a question. The value is the address of the text that you read.
    #[arg(long, value_name = "URL")]
    pub(crate) accept_agreement: Option<String>,
    /// Permit a version that cannot examine the accounts of the players.
    #[arg(long)]
    pub(crate) accept_unchecked_players: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Backup {
    /// Copy the worlds of a stopped server into a new backup.
    Create {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
    },
    /// List the backups of a server.
    List {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
    },
    /// Replace the worlds of a stopped server with the worlds of a backup.
    Restore {
        /// The name of the server.
        #[arg(value_parser = server_name)]
        server: ServerName,
        /// The number of the backup in the list. Without a number, the software uses the newest backup.
        backup: Option<u64>,
        /// Confirm the restoration without a question. The value is the name of the server.
        #[arg(long, value_name = "SERVER")]
        confirm: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum Config {
    /// Show the final configuration.
    Show {
        /// Also show the source of each value.
        #[arg(long)]
        sources: bool,
    },
    /// Change one value.
    Set {
        /// The full name of the value, for example `servers.survival.memory_mib`.
        key: String,
        /// The new value.
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Remove your change of one value. The software then uses its default or a different file.
    Reset {
        /// The full name of the value.
        key: String,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum DependencyCommand {
    /// List the installation methods that are available on this computer.
    List {
        /// The program: `java-8`, `java-17`, `java-21`, `java-25`, or `xna`.
        #[arg(value_parser = dependency)]
        dependency: Dependency,
    },
    /// Install a program with one of these methods.
    Install {
        /// The program: `java-8`, `java-17`, `java-21`, `java-25`, or `xna`.
        #[arg(value_parser = dependency)]
        dependency: Dependency,
        /// The identifier of the method. Without this option, the software asks you.
        #[arg(long)]
        method: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum Daemon {
    /// Tell if the daemon operates.
    Status,
    /// Save the worlds, and stop all servers and the daemon.
    Stop,
}

fn server_name(text: &str) -> Result<ServerName, String> {
    text.to_owned().try_into()
}

fn game_id(text: &str) -> Result<GameId, String> {
    text.to_owned().try_into()
}

/// Reads the name of a dependency.
fn dependency(text: &str) -> Result<Dependency, String> {
    let known = [8, 17, 21, 25]
        .map(|version| Dependency::Java { version })
        .into_iter()
        .chain([
            Dependency::Xna,
            Dependency::Cloudflared,
            Dependency::Tailscale,
        ]);
    let mut known = known.filter(|dependency| dependency_name(*dependency) == text);
    known.next().ok_or_else(|| {
        "use one of these names: java-8, java-17, java-21, java-25, xna, cloudflared, tailscale"
            .to_owned()
    })
}

/// The name of a dependency in a command.
pub(crate) fn dependency_name(dependency: Dependency) -> String {
    match dependency {
        Dependency::Java { version } => format!("java-{version}"),
        Dependency::Xna => "xna".to_owned(),
        Dependency::Cloudflared => "cloudflared".to_owned(),
        Dependency::Tailscale => "tailscale".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_definition_of_the_arguments_is_correct() {
        Arguments::command().debug_assert();
    }

    #[test]
    fn reads_the_name_of_each_dependency() {
        for name in ["java-8", "java-25", "xna", "cloudflared", "tailscale"] {
            assert_eq!(dependency_name(dependency(name).unwrap()), name);
        }
        for name in ["java", "java-16", "Java 25", ""] {
            assert!(dependency(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_console_command_can_contain_options() {
        let arguments = ["gsm", "console", "a", "save-all", "--flush", "-x"];
        let Command::Work(Work::Console { command, .. }) = Arguments::parse_from(arguments).command
        else {
            panic!("this is a console command");
        };
        assert_eq!(command, ["save-all", "--flush", "-x"]);
    }
}
