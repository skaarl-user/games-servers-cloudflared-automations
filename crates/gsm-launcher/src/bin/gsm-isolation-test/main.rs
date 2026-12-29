//! The isolation tests of ADR 0011.
//!
//! The program starts a copy of itself as a hacked game server. This copy does the actions of an attacker.
//! First, it operates without isolation. Each action must then be possible, because a test that cannot fail is useless.
//! Then it operates in the isolation, and each action must fail.
//!
//! The options add tests with real programs. The document `docs/setup/isolation-tests.md` describes them.
#![forbid(unsafe_code)]

mod attack;
mod computer;
mod games;
mod results;
mod server;

use std::{path::PathBuf, process::ExitCode};

use gsm_core::game::Version;
use results::Results;

/// The version in `packaging/windows/test-isolation.ps1`.
const DEFAULT_MINECRAFT: &str = "26.4.1";

/// The real programs to test.
#[derive(Debug)]
struct Options {
    /// The directory of a Java development kit.
    java: Option<PathBuf>,
    /// The directory of the Minecraft server. This test also needs `java`.
    minecraft: Option<PathBuf>,
    /// The version of this server, because some versions need a correction.
    minecraft_version: Version,
    /// The directory of the Terraria server.
    terraria: Option<PathBuf>,
    /// Do not do the attacks and the general tests. An earlier start of this program already did them.
    only_games: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1).peekable();
    if arguments.peek().map(String::as_str) == Some(attack::COMMAND) {
        return attack::run(&arguments.nth(1).unwrap_or_default());
    }
    let options = match read(arguments) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let mut results = Results::default();
    if let Err(error) = run(&options, &mut results).await {
        results.add("the test program operates", Err(error));
    }
    results.finish()
}

fn read(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        java: None,
        minecraft: None,
        minecraft_version: DEFAULT_MINECRAFT.parse()?,
        terraria: None,
        only_games: false,
    };
    while let Some(argument) = arguments.next() {
        let value = arguments.next().ok_or("The last option has no value.")?;
        match argument.as_str() {
            "--java" => options.java = Some(value.into()),
            "--minecraft" => options.minecraft = Some(value.into()),
            "--minecraft-version" => options.minecraft_version = value.parse()?,
            "--terraria" => options.terraria = Some(value.into()),
            "--only" if value == "games" => options.only_games = true,
            _ => return Err(format!("There is no option with the name {argument}.")),
        }
    }
    if options.minecraft.is_some() && options.java.is_none() {
        return Err("The option --minecraft needs the option --java.".to_owned());
    }
    if options.only_games && options.java.is_none() && options.terraria.is_none() {
        return Err("The option --only games needs a game.".to_owned());
    }
    Ok(options)
}

async fn run(options: &Options, results: &mut Results) -> Result<(), String> {
    let computer = computer::Computer::prepare().map_err(|error| error.to_string())?;
    if !options.only_games {
        server::run(&computer, results).await?;
    }
    if let Some(java) = &options.java {
        if let Err(error) = games::java(&computer, java, results).await {
            results.add("the test of Java operates", Err(error));
        }
        if let Some(minecraft) = &options.minecraft
            && let Err(error) = games::minecraft(
                &computer,
                java,
                minecraft,
                &options.minecraft_version,
                results,
            )
            .await
        {
            results.add("the test of Minecraft operates", Err(error));
        }
    }
    if let Some(terraria) = &options.terraria
        && let Err(error) = games::terraria(&computer, terraria, results).await
    {
        results.add("the test of Terraria operates", Err(error));
    }
    #[cfg(windows)]
    if !options.only_games {
        results.add(
            "a server starts also if a different program limits the daemon with a job",
            server::in_a_job(&computer).await,
        );
    }
    Ok(())
}
