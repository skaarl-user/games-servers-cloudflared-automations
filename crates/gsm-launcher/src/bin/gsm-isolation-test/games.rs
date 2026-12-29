//! The tests with real programs: Java 25, and the Terraria server.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use gsm_core::{
    config::MemoryMib,
    game::{ConsoleEncoding, Outgoing},
};
use gsm_os::{
    isolation::{Launch, Stop},
    relay::{Limits, Relay},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

use crate::{
    attack,
    computer::{Computer, computer_name, server_name},
    results::Results,
    server::{expect, free_port, players, read_until, start, text},
};

/// Terraria makes a world at its first start. This can be slow.
const START_LIMIT: Duration = Duration::from_secs(300);
const STOP_LIMIT: Duration = Duration::from_secs(60);

const PROBE: &str = include_str!("Probe.java");

/// Minecraft operates also if Java cannot do these operations.
const NOT_NECESSARY: [&str; 2] = ["is-writable", "temporary-file"];

/// Tests the operations of a Java game server.
///
/// `java` is the directory of a Java development kit.
pub(crate) async fn java(
    computer: &Computer,
    java: &Path,
    results: &mut Results,
) -> Result<(), String> {
    let name = server_name("java").map_err(text)?;
    let directory = computer.server_directory(&name).map_err(text)?;
    fs::write(directory.join("Probe.java"), PROBE).map_err(text)?;
    let compiler = Command::new(java_program(java, "javac"))
        .arg("Probe.java")
        .current_dir(&directory)
        .output()
        .map_err(text)?;
    if !compiler.status.success() {
        return Err(String::from_utf8_lossy(&compiler.stderr).into_owned());
    }
    Results::title("A Java game server in the isolation");
    let launch = |java: &Path, directory: &Path| {
        let port = free_port()?;
        Ok::<_, String>(Launch {
            name: name.clone(),
            directory: directory.to_owned(),
            program: java_program(java, "java"),
            arguments: vec![
                "-Xmx256M".to_owned(),
                "-cp".to_owned(),
                ".".to_owned(),
                "Probe".to_owned(),
                port.to_string(),
                computer.targets.private_file.display().to_string(),
            ],
            readable: vec![java.to_owned()],
            port,
            outgoing: Outgoing::Https,
            memory: MemoryMib::try_from(1024)?,
            console_encoding: ConsoleEncoding::Utf8,
            stop: Stop {
                command: "exit".parse()?,
                time_limit: STOP_LIMIT,
            },
        })
    };
    let found = probe(computer, &launch(java, &directory)?).await;
    // Java 24 and later read the parent folders of their files at the start. Windows refuses this (ADR 0011).
    #[cfg(windows)]
    let found = if found.iter().any(|(_, result)| result.is_err()) {
        Results::note("Java does not operate with the normal paths. Its results are:");
        for (name, result) in found {
            Results::note(&format!("  {name}: {result:?}"));
        }
        Results::note(
            "The next results are for two virtual drives, one for Java and one for the server.",
        );
        let java = crate::drive::VirtualDrive::new(java).map_err(text)?;
        let directory = crate::drive::VirtualDrive::new(&directory).map_err(text)?;
        probe(computer, &launch(java.path(), directory.path())?).await
    } else {
        found
    };
    for (name, result) in found {
        results.add(&format!("Java: {name}"), result);
    }
    Ok(())
}

fn java_program(java: &Path, name: &str) -> PathBuf {
    let suffix = std::env::consts::EXE_SUFFIX;
    java.join("bin").join(format!("{name}{suffix}"))
}

/// The names of the tests, and their results.
type Found = Vec<(String, Result<(), String>)>;

async fn probe(computer: &Computer, launch: &Launch) -> Found {
    let mut found = Vec::new();
    let result = operate(computer, launch, &mut found).await;
    found.push(("starts, accepts a player, and stops".to_owned(), result));
    found
}

async fn operate(computer: &Computer, launch: &Launch, found: &mut Found) -> Result<(), String> {
    let mut server = start(computer, launch).await?;
    let (lines, _output) = read_until(server.output, attack::READY).await?;
    for line in lines.lines() {
        let (result, name) = line.split_once(' ').unwrap_or((line, ""));
        let name = name.split(':').next().unwrap_or_default();
        let attacks = name.starts_with("attack");
        match result {
            "POSSIBLE" | "REFUSED" if attacks == (result == "REFUSED") => {
                found.push((name.to_owned(), Ok(())));
            }
            "REFUSED" if NOT_NECESSARY.contains(&name) => Results::note(line),
            "POSSIBLE" | "REFUSED" => found.push((name.to_owned(), Err(line.to_owned()))),
            _ => Results::note(line),
        }
    }
    players(server.relay.clone(), launch.port).await?;
    server.console.write_all(b"exit\n").map_err(text)?;
    let code = timeout(STOP_LIMIT, server.process.wait())
        .await
        .map_err(|_| "the server does not obey the stop command")?;
    expect(code.map_err(text)? == 0, "the exit code is not 0")?;
    let world = fs::read_to_string(launch.directory.join(attack::WORLD)).map_err(text)?;
    expect(world == "saved", "the world is not correct")
}

/// Tests the real Terraria server.
///
/// `files` is the directory `Linux` or `Windows` of the server archive.
pub(crate) async fn terraria(
    computer: &Computer,
    files: &Path,
    results: &mut Results,
) -> Result<(), String> {
    let name = server_name("terraria").map_err(text)?;
    let directory = computer.server_directory(&name).map_err(text)?;
    copy(files, &directory).map_err(text)?;
    fs::create_dir_all(directory.join("worlds")).map_err(text)?;
    let port = free_port()?;
    let world = PathBuf::from("worlds").join("test.wld");
    let settings = [
        format!("world={}", world.display()),
        "worldpath=worlds".to_owned(),
        "worldname=test".to_owned(),
        "autocreate=1".to_owned(),
        "banlist=banlist.txt".to_owned(),
        "maxplayers=4".to_owned(),
        "password=isolation-test".to_owned(),
        "upnp=0".to_owned(),
        format!("port={port}"),
    ];
    fs::write(directory.join("server.conf"), settings.join("\r\n")).map_err(text)?;
    let program = if cfg!(windows) {
        "TerrariaServer.exe"
    } else {
        "TerrariaServer.bin.x86_64"
    };
    let launch = Launch {
        name,
        directory,
        program: program.into(),
        arguments: ["-config", "server.conf", "-ip", "127.0.0.1", "-noupnp"]
            .map(str::to_owned)
            .into(),
        readable: Vec::new(),
        port,
        outgoing: Outgoing::None,
        memory: MemoryMib::try_from(2048)?,
        console_encoding: if cfg!(windows) {
            ConsoleEncoding::Utf16
        } else {
            ConsoleEncoding::Utf8
        },
        stop: Stop {
            command: "exit".parse()?,
            time_limit: STOP_LIMIT,
        },
    };
    Results::title("The Terraria server in the isolation");
    let result = play(computer, &launch, &launch.directory.join(world)).await;
    results.add(
        "Terraria starts, accepts a player, saves the world, and stops",
        result,
    );
    Ok(())
}

async fn play(computer: &Computer, launch: &Launch, world: &Path) -> Result<(), String> {
    let mut server = start(computer, launch).await?;
    // Read all output. If not, the pipe becomes full and the server stops.
    let mut output = server.output;
    let log = tokio::task::spawn_blocking(move || {
        let mut log = Vec::new();
        let _ = io::copy(&mut output, &mut log);
        String::from_utf8_lossy(&log).into_owned()
    });
    let result = async {
        let relay = server.relay.clone();
        let end = Instant::now() + START_LIMIT;
        while !relay.is_ready().await {
            expect(Instant::now() < end, "the server does not open its port")?;
            sleep(Duration::from_secs(1)).await;
        }
        let answer = greet(relay).await?;
        expect(!answer.is_empty(), "the server does not answer")?;
        // Terraria sends the name of the computer to each person who connects.
        let name = computer_name().map_err(text)?.to_lowercase();
        let answer = String::from_utf8_lossy(&answer).to_lowercase();
        expect(
            !answer.contains(&name),
            "the players can see the name of this computer",
        )?;
        let time = std::time::SystemTime::now();
        server.console.write_all(b"exit\n").map_err(text)?;
        let code = timeout(STOP_LIMIT, server.process.wait())
            .await
            .map_err(|_| "the server does not obey the stop command")?;
        expect(code.map_err(text)? == 0, "the exit code is not 0")?;
        let saved = fs::metadata(world)
            .and_then(|file| file.modified())
            .map_err(text)?;
        expect(saved >= time, "the server did not save the world")
    };
    let result = result.await;
    if result.is_err() {
        let _ = server.process.stop_by_force();
        if let Ok(log) = log.await {
            println!("The last lines of the server:");
            for line in log.lines().rev().take(20).collect::<Vec<_>>().iter().rev() {
                println!("  {line}");
            }
        }
    }
    result
}

/// Sends the first message of a player. The result is the answer.
async fn greet(relay: Relay) -> Result<Vec<u8>, String> {
    let players = TcpListener::bind("127.0.0.1:0").await.map_err(text)?;
    let address = players.local_addr().map_err(text)?;
    let serve = tokio::spawn(async move { relay.serve(players, Limits::default()).await });
    let exchange = async {
        let mut player = TcpStream::connect(address).await?;
        // The length of the message, the type 1, and the version of the game with its length.
        player.write_all(b"\x0f\0\x01\x0bTerraria318").await?;
        let mut answer = vec![0; 1000];
        let size = player.read(&mut answer).await?;
        answer.truncate(size);
        Ok::<_, io::Error>(answer)
    };
    let answer = timeout(STOP_LIMIT, exchange)
        .await
        .map_err(|_| "the server does not answer the player")?;
    serve.abort();
    answer.map_err(text)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
