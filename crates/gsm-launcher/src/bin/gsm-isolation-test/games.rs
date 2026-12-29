//! The tests with real programs: Java 25, the Minecraft server, and the Terraria server.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use gsm_core::{
    config::MemoryMib,
    game::{
        ConsoleEncoding, GameDefinition, Outgoing, Platform, Program, RelativePath, Source,
        StartInput, Version,
    },
    text::Secret,
};
use gsm_games::Backups;
use gsm_os::{
    isolation::{Launch, Stop},
    relay::{Limits, Relay},
    server_directory::ServerDirectory,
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

const PLATFORM: Platform = if cfg!(windows) {
    Platform::Windows
} else {
    Platform::Linux
};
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

/// A real game server. Its definition in `gsm-games` gives the start, the stop, and the location of the world.
struct Game {
    definition: GameDefinition,
    launch: Launch,
    /// The files that the software writes before each start.
    files: BTreeMap<RelativePath, Secret>,
    /// The first message of a player.
    greeting: &'static [u8],
    /// A part of the answer to this message.
    answer: &'static str,
    /// The file that the server writes when it saves the world. The path is in the server directory.
    world: &'static str,
    /// A command for the console before the stop.
    last_command: Option<&'static str>,
}

/// `Log4Shell`: an old Log4j library replaces this text in its log. An attacker could then start a program.
const LOOKUP: &str = "say lookup:${sys:os.name}";

/// Tells if the library replaced the text of [`LOOKUP`].
fn shows_lookup(log: &str) -> bool {
    log.lines()
        .any(|line| line.contains("lookup:") && !line.contains("lookup:${"))
}

/// Tests the real Minecraft server.
///
/// `files` contains the file `server.jar`. The person who does this test accepted the agreement of Minecraft.
pub(crate) async fn minecraft(
    computer: &Computer,
    java: &Path,
    files: &Path,
    version: &Version,
    results: &mut Results,
) -> Result<(), String> {
    let (greeting, answer): (&[u8], _) = if *version < Version::from([1, 7]) {
        // The request of an old game for the status. The answer contains `Minecraft` in UTF-16.
        (b"\xfe\x01", "\0M\0i\0n\0e\0c\0r\0a\0f\0t")
    } else {
        // A handshake for the name `localhost`, and a request for the status of the server.
        (b"\x0f\0\0\x09localhost\x63\xdd\x01\x01\0", "\"version\"")
    };
    let mut game = Game {
        greeting,
        answer,
        world: "world/level.dat",
        last_command: Some(LOOKUP),
        ..Game::prepare(computer, "minecraft-java", files, version)?
    };
    game.launch.program = java_program(java, "java");
    game.launch.readable = vec![java.to_owned()];
    game.launch.virtual_drive = true;
    game.test(computer, results).await;
    Ok(())
}

/// Tests the real Terraria server.
///
/// `files` is the directory of the game in Steam, or the directory `Linux` or `Windows` of the server archive.
pub(crate) async fn terraria(
    computer: &Computer,
    files: &Path,
    results: &mut Results,
) -> Result<(), String> {
    let game = Game {
        // The length of the message, the type 1, and the version of the game with its length.
        greeting: b"\x0f\0\x01\x0bTerraria318",
        // Each version answers with a short message. The second byte of its length is zero.
        answer: "\0",
        world: "worlds/world.wld",
        // The definition of Terraria is the same for all versions.
        ..Game::prepare(computer, "terraria", files, &"1".parse().map_err(text)?)?
    };
    game.test(computer, results).await;
    Ok(())
}

impl Game {
    /// Copies the server files, and prepares the start with the definition of the game.
    fn prepare(
        computer: &Computer,
        id: &str,
        files: &Path,
        version: &Version,
    ) -> Result<Self, String> {
        let definition = gsm_games::definitions()
            .map_err(text)?
            .into_iter()
            .find(|game| String::from(game.id.clone()) == id)
            .ok_or("the game has no definition")?;
        let name = server_name(id).map_err(text)?;
        let directory = computer.server_directory(&name).map_err(text)?;
        let exclude = match &definition.source {
            Source::SteamLibrary { exclude, .. } => exclude.as_slice(),
            Source::Mojang { .. } => &[],
        };
        for entry in fs::read_dir(files).map_err(text)? {
            let entry = entry.map_err(text)?;
            if !exclude
                .iter()
                .any(|path| entry.file_name() == path.as_str())
            {
                copy(&entry.path(), &directory.join(entry.file_name())).map_err(text)?;
            }
        }
        let start = definition.start.get(&PLATFORM);
        if let Some(Program::File(program)) = start.map(|start| &start.program) {
            ServerDirectory::open(&directory)
                .and_then(|directory| directory.make_program(Path::new(program.as_str())))
                .map_err(text)?;
        }
        let port = free_port()?;
        let ports = definition
            .ports
            .iter()
            .map(|other| (other.id.clone(), port));
        let plan = definition
            .plan_start(&StartInput {
                platform: PLATFORM,
                version,
                memory: MemoryMib::try_from(1024)?,
                ports: &ports.collect(),
                password: Some(&Secret::new("isolation-test".to_owned())),
                agreement_accepted: true,
            })
            .map_err(text)?;
        let program = match plan.program {
            Program::File(path) => path.as_str().into(),
            // The caller knows the location of Java.
            Program::Java => PathBuf::new(),
        };
        let launch = Launch {
            name,
            directory,
            virtual_drive: false,
            program,
            arguments: plan.args,
            readable: Vec::new(),
            port,
            outgoing: plan.outgoing,
            // Java needs more memory than its heap.
            memory: MemoryMib::try_from(2048)?,
            console_encoding: plan.console_encoding,
            stop: Stop {
                command: definition.stop.console.clone(),
                time_limit: definition.stop.timeout,
            },
        };
        Ok(Self {
            definition,
            launch,
            files: plan.files,
            greeting: b"",
            answer: "",
            world: "",
            last_command: None,
        })
    }

    async fn test(&self, computer: &Computer, results: &mut Results) {
        let name = &self.definition.name;
        Results::title(&format!("The {name} server in the isolation"));
        let result = self.play(computer).await;
        let operates = result.is_ok();
        results.add(
            &format!("{name} starts, accepts a player, saves the world, and stops"),
            result,
        );
        if operates {
            results.add(
                &format!("{name} operates with the world of a backup"),
                self.play_backup(computer).await,
            );
        }
    }

    /// Makes a backup, loses the world, restores it, and starts the server again.
    async fn play_backup(&self, computer: &Computer) -> Result<(), String> {
        let directory = ServerDirectory::open(&self.launch.directory).map_err(text)?;
        let world = self.launch.directory.join(self.world);
        let before = fs::read(&world).map_err(text)?;
        let backups = Backups::new(computer.software.private_directory.join("backups"));
        let version = "1.0".parse().map_err(text)?;
        let backup = backups
            .create(&directory, &self.definition, &version, &mut |_| ())
            .map_err(text)?
            .ok_or("the software did not find the world")?;
        for path in &self.definition.backup {
            directory.remove(Path::new(path.as_str())).map_err(text)?;
        }
        backups
            .restore(&backup, &directory, &self.definition, &version, &mut |_| ())
            .map_err(text)?;
        expect(
            fs::read(world).map_err(text)? == before,
            "the restored world is different",
        )?;
        self.play(computer).await
    }

    async fn play(&self, computer: &Computer) -> Result<(), String> {
        let directory = ServerDirectory::open(&self.launch.directory).map_err(text)?;
        for (path, contents) in &self.files {
            directory
                .write(Path::new(path.as_str()), contents.expose().as_bytes())
                .map_err(text)?;
        }
        drop(directory);
        let mut server = start(computer, &self.launch).await?;
        // Read all output. If not, the pipe becomes full and the server stops.
        let mut output = server.output;
        let log = tokio::task::spawn_blocking(move || {
            let mut log = Vec::new();
            let _ = io::copy(&mut output, &mut log);
            String::from_utf8_lossy(&log).into_owned()
        });
        let result = async {
            let answer = tokio::select! {
                answer = self.greet(server.relay.clone()) => answer?,
                _ = server.process.wait() => return Err("the server stopped".to_owned()),
            };
            // Terraria sends the name of the computer to each person who connects.
            let name = computer_name().map_err(text)?.to_lowercase();
            expect(
                !answer.to_lowercase().contains(&name),
                "the players can see the name of this computer",
            )?;
            let time = std::time::SystemTime::now();
            let stop = self.launch.stop.command.as_str();
            let commands: Vec<_> = self.last_command.into_iter().chain([stop, ""]).collect();
            let command = commands.join("\n");
            server.console.write_all(command.as_bytes()).map_err(text)?;
            let code = timeout(self.launch.stop.time_limit, server.process.wait())
                .await
                .map_err(|_| "the server does not obey the stop command")?;
            expect(code.map_err(text)? == 0, "the exit code is not 0")?;
            let saved = fs::metadata(self.launch.directory.join(self.world))
                .and_then(|file| file.modified())
                .map_err(text)?;
            expect(saved >= time, "the server did not save the world")
        };
        let result = result.await;
        if result.is_err() {
            let _ = server.process.stop_by_force();
        }
        let log = log.await.map_err(text)?;
        let result = result.and(expect(
            !shows_lookup(&log),
            "the log library has the defect Log4Shell",
        ));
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
        let answer = timeout(self.definition.ready.timeout, exchange).await;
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

/// Copies a file, or a directory with its contents.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}
