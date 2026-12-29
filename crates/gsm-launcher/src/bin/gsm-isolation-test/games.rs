//! The tests with real programs: Java 25, the Minecraft server, and the Terraria server.

use std::{
    fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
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

/// The games make a world at their first start. This can be slow.
const START_LIMIT: Duration = Duration::from_secs(300);
const STOP_LIMIT: Duration = Duration::from_secs(60);
const ANSWER_LIMIT: Duration = Duration::from_secs(10);

const PROBE: &str = include_str!("Probe.java");

/// Java asks Windows for the properties of the drive in these operations. An `AppContainer` cannot get them.
/// Minecraft operates without them: it handles these errors.
const NOT_NECESSARY: [&str; 3] = ["free-space", "is-writable", "temporary-file"];

/// The number of lines of a server that the program shows after a failure.
const SHOWN_LINES: usize = 60;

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
    let port = free_port()?;
    let launch = Launch {
        name,
        directory: directory.clone(),
        virtual_drive: true,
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
    };
    let mut found = Vec::new();
    let result = operate(computer, &launch, &mut found).await;
    found.push(("starts, accepts a player, and stops".to_owned(), result));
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
            "REFUSED" if cfg!(windows) && NOT_NECESSARY.contains(&name) => Results::note(line),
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

/// A real game server.
struct Game {
    name: &'static str,
    launch: Launch,
    /// The first message of a player.
    greeting: &'static [u8],
    /// A part of the answer to this message.
    answer: &'static str,
    /// The file that the server writes when it saves the world. The path is in the server directory.
    world: PathBuf,
}

/// Tests the real Minecraft server.
///
/// `files` contains the file `server.jar`. The person who does this test accepted the agreement of Minecraft.
pub(crate) async fn minecraft(
    computer: &Computer,
    java: &Path,
    files: &Path,
    results: &mut Results,
) -> Result<(), String> {
    let name = server_name("minecraft").map_err(text)?;
    let directory = computer.server_directory(&name).map_err(text)?;
    fs::copy(files.join("server.jar"), directory.join("server.jar")).map_err(text)?;
    fs::write(directory.join("eula.txt"), "eula=true\n").map_err(text)?;
    let port = free_port()?;
    let settings = [
        "level-name=world".to_owned(),
        "online-mode=true".to_owned(),
        "server-ip=127.0.0.1".to_owned(),
        format!("server-port={port}"),
        "view-distance=3".to_owned(),
        "white-list=true".to_owned(),
    ];
    fs::write(directory.join("server.properties"), settings.join("\n")).map_err(text)?;
    let game = Game {
        name: "Minecraft",
        launch: Launch {
            name,
            directory,
            virtual_drive: true,
            program: java_program(java, "java"),
            arguments: ["-Xmx1024M", "-jar", "server.jar", "--nogui"]
                .map(str::to_owned)
                .into(),
            readable: vec![java.to_owned()],
            port,
            outgoing: Outgoing::Https,
            memory: MemoryMib::try_from(2048)?,
            console_encoding: ConsoleEncoding::Utf8,
            stop: Stop {
                command: "stop".parse()?,
                time_limit: STOP_LIMIT,
            },
        },
        // A handshake for the name `localhost`, and a request for the status of the server.
        greeting: b"\x0f\0\0\x09localhost\x63\xdd\x01\x01\0",
        answer: "\"version\"",
        world: PathBuf::from("world").join("level.dat"),
    };
    game.test(computer, results).await;
    Ok(())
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
    let (program, console_encoding) = if cfg!(windows) {
        ("TerrariaServer.exe", ConsoleEncoding::Utf16)
    } else {
        ("TerrariaServer.bin.x86_64", ConsoleEncoding::Utf8)
    };
    let game = Game {
        name: "Terraria",
        launch: Launch {
            name,
            directory,
            virtual_drive: false,
            program: program.into(),
            arguments: ["-config", "server.conf", "-ip", "127.0.0.1", "-noupnp"]
                .map(str::to_owned)
                .into(),
            readable: Vec::new(),
            port,
            outgoing: Outgoing::None,
            memory: MemoryMib::try_from(2048)?,
            console_encoding,
            stop: Stop {
                command: "exit".parse()?,
                time_limit: STOP_LIMIT,
            },
        },
        // The length of the message, the type 1, and the version of the game with its length.
        greeting: b"\x0f\0\x01\x0bTerraria318",
        // The name of the world.
        answer: "test",
        world,
    };
    game.test(computer, results).await;
    Ok(())
}

impl Game {
    async fn test(&self, computer: &Computer, results: &mut Results) {
        Results::title(&format!("The {} server in the isolation", self.name));
        results.add(
            &format!(
                "{} starts, accepts a player, saves the world, and stops",
                self.name
            ),
            self.play(computer).await,
        );
    }

    async fn play(&self, computer: &Computer) -> Result<(), String> {
        let mut server = start(computer, &self.launch).await?;
        // Read all output. If not, the pipe becomes full and the server stops.
        let mut output = server.output;
        let log = tokio::task::spawn_blocking(move || {
            let mut log = Vec::new();
            let _ = io::copy(&mut output, &mut log);
            String::from_utf8_lossy(&log).into_owned()
        });
        let result = async {
            let answer = self.greet(server.relay.clone()).await?;
            // Terraria sends the name of the computer to each person who connects.
            let name = computer_name().map_err(text)?.to_lowercase();
            expect(
                !answer.to_lowercase().contains(&name),
                "the players can see the name of this computer",
            )?;
            let time = std::time::SystemTime::now();
            let command = format!("{}\n", self.launch.stop.command.as_str());
            server.console.write_all(command.as_bytes()).map_err(text)?;
            let code = timeout(STOP_LIMIT, server.process.wait())
                .await
                .map_err(|_| "the server does not obey the stop command")?;
            expect(code.map_err(text)? == 0, "the exit code is not 0")?;
            let saved = fs::metadata(self.launch.directory.join(&self.world))
                .and_then(|file| file.modified())
                .map_err(text)?;
            expect(saved >= time, "the server did not save the world")
        };
        let result = result.await;
        if result.is_err() {
            let _ = server.process.stop_by_force();
        }
        let log = log.await.map_err(text)?;
        let lines: Vec<_> = log.lines().collect();
        if result.is_err() {
            println!("The last lines of the server:");
            for line in &lines[lines.len().saturating_sub(SHOWN_LINES)..] {
                println!("  {line}");
            }
        } else {
            // These lines can show a function that the isolation refuses.
            for line in lines.iter().filter(|line| line.contains("/ERROR]")) {
                Results::note(line);
            }
        }
        result
    }

    /// Connects as a player until the server gives the correct answer.
    async fn greet(&self, relay: Relay) -> Result<String, String> {
        let players = TcpListener::bind("127.0.0.1:0").await.map_err(text)?;
        let address = players.local_addr().map_err(text)?;
        let serve = tokio::spawn(async move { relay.serve(players, Limits::default()).await });
        let exchange = async {
            loop {
                // Before the server is ready, the relay closes the connection.
                if let Ok(answer) = self.exchange(address).await
                    && answer.contains(self.answer)
                {
                    return answer;
                }
                sleep(Duration::from_secs(1)).await;
            }
        };
        let answer = timeout(START_LIMIT, exchange).await;
        serve.abort();
        answer.map_err(|_| "the server does not answer the player".to_owned())
    }

    async fn exchange(&self, address: SocketAddr) -> io::Result<String> {
        let mut player = TcpStream::connect(address).await?;
        player.write_all(self.greeting).await?;
        let mut answer = vec![0; 4000];
        let size = timeout(ANSWER_LIMIT, player.read(&mut answer)).await??;
        Ok(String::from_utf8_lossy(&answer[..size]).into_owned())
    }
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
