//! The command-line interface of the game server manager.
#![forbid(unsafe_code)]

mod config_files;

use std::{
    error::Error,
    io::{self, Write},
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use gsm_core::config::{ConfigError, resolve};

use config_files::ConfigDirectories;

/// Hosts and manages game servers.
#[derive(Debug, Parser)]
#[command(name = "gsm", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Shows the configuration.
    #[command(subcommand)]
    Config(ConfigCommand),
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Shows the final configuration.
    Show {
        /// Also show the source of each value.
        #[arg(long)]
        sources: bool,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Config(ConfigCommand::Show { sources }) => show_config(sources),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn show_config(sources: bool) -> Result<(), Box<dyn Error>> {
    let directories = ConfigDirectories::from_environment(|name| std::env::var_os(name))?;
    let games = gsm_games::definitions()?;
    let resolved = resolve(directories.read()?, &games).map_err(|errors| describe(&errors))?;
    match io::stdout().write_all(resolved.to_toml(sources).as_bytes()) {
        // The reader stopped early, for example `gsm config show | head -1`.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}

fn describe(errors: &[ConfigError]) -> String {
    let lines: Vec<_> = errors.iter().map(ToString::to_string).collect();
    format!(
        "The configuration is not correct. Correct these values:\n  {}",
        lines.join("\n  ")
    )
}
