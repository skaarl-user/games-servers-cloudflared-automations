//! The tests with the attacker as the game server.

use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, PipeReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use gsm_core::{
    config::MemoryMib,
    game::{ConsoleEncoding, Outgoing},
};
use gsm_os::{
    isolation::{self, GameServer, Launch, MemoryLimit, Software, StartError, Stop},
    relay::Limits,
    server_directory::ServerDirectory,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

use crate::{
    attack::{self, Attack, Mode, names},
    computer::{Computer, PRIVATE, server_name},
    results::Results,
};

type Attacks = BTreeMap<String, Result<String, String>>;

/// The time for one step of a test.
const LIMIT: Duration = Duration::from_secs(120);
/// The time that the attacker has to obey the stop command.
const STOP_LIMIT: Duration = Duration::from_secs(5);
/// The attacker operates with less memory than this.
const MEMORY_MIB: u32 = 512;

pub(crate) async fn run(computer: &Computer, results: &mut Results) -> Result<(), String> {
    #[cfg(windows)]
    for fact in gsm_os::attack::facts() {
        Results::note(&fact);
    }
    Results::title("Without isolation: each action must be possible");
    let possible = without_isolation(computer)?;
    for (name, result) in &possible {
        // These results depend on the network, on the desktop, and on the rights of the user.
        let can_fail = [
            names::INTERNET,
            names::LOCAL_NETWORK,
            names::CLIPBOARD,
            names::SCREEN,
            names::KEYS,
            names::WINDOW,
        ];
        if result.is_err() && can_fail.contains(&name.as_str()) {
            Results::note(&format!(
                "this computer cannot {name}, so the test has less value: {result:?}"
            ));
        } else {
            results.add(name, result.clone().map(drop));
        }
    }

    for (outgoing, title) in [
        (
            Outgoing::None,
            "In the isolation, without outgoing connections (Terraria)",
        ),
        (
            Outgoing::Https,
            "In the isolation, with outgoing connections (Minecraft)",
        ),
    ] {
        Results::title(title);
        // The other tests continue after a failure, because their results help to find the cause.
        if let Err(error) = in_isolation(computer, outgoing, &possible, results).await {
            results.add("the server starts in the isolation", Err(error));
        }
    }

    Results::title("The start and the stop of a game server");
    results.add(
        "a hole in the isolation prevents the start",
        hole(computer).await,
    );
    results.add(
        "a launcher without a report prevents the start",
        no_report(computer).await,
    );
    results.add(
        "the end of the daemon saves the world",
        daemon_ends(computer).await,
    );
    results.add(
        "a server that does not stop is stopped after its time limit",
        time_limit(computer).await,
    );
    results.add(
        "the user can stop a server by force",
        by_force(computer).await,
    );
    memory(computer, results).await;
    Ok(())
}

/// Makes the directory of a game server that contains the attacker.
fn prepare(computer: &Computer, name: &str) -> Result<PathBuf, String> {
    let name = server_name(name).map_err(text)?;
    let directory = computer.server_directory(&name).map_err(text)?;
    put_attacker(&directory)?;
    Ok(directory)
}

fn put_attacker(directory: &Path) -> Result<(), String> {
    let program = std::env::current_exe().map_err(text)?;
    fs::copy(program, directory.join(program_name())).map_err(text)?;
    fs::write(directory.join(attack::SETTINGS), "").map_err(text)
}

fn program_name() -> String {
    format!("attacker{}", std::env::consts::EXE_SUFFIX)
}

fn arguments(computer: &Computer, port: u16, mode: Mode) -> Result<Vec<String>, String> {
    let task = attack::Task {
        targets: computer.targets.clone(),
        port,
        mode,
    };
    Ok(vec![
        attack::COMMAND.to_owned(),
        serde_json::to_string(&task).map_err(text)?,
    ])
}

fn launch(computer: &Computer, name: &str, mode: Mode) -> Result<Launch, String> {
    let port = free_port()?;
    Ok(Launch {
        name: server_name(name).map_err(text)?,
        directory: prepare(computer, name)?,
        virtual_drive: false,
        program: program_name().into(),
        arguments: arguments(computer, port, mode)?,
        readable: Vec::new(),
        port,
        outgoing: Outgoing::None,
        memory: MemoryMib::try_from(MEMORY_MIB)?,
        console_encoding: ConsoleEncoding::Utf8,
        stop: Stop {
            command: "exit".parse()?,
            time_limit: STOP_LIMIT,
        },
    })
}

/// A port that no program uses now.
pub(crate) fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(text)
}

pub(crate) async fn start(computer: &Computer, launch: &Launch) -> Result<GameServer, String> {
    isolation::start(&computer.software, launch)
        .await
        .map_err(text)
}

fn without_isolation(computer: &Computer) -> Result<Attacks, String> {
    // Windows gives fewer rights to a program in the directory of a game server, also without isolation.
    let directory = computer.control_directory().map_err(text)?;
    put_attacker(&directory)?;
    let output = Command::new(directory.join(program_name()))
        .args(arguments(computer, 0, Mode::Attack)?)
        .current_dir(&directory)
        .stdin(Stdio::null())
        .output()
        .map_err(text)?;
    remove_link(&directory);
    // A test without attacks would always pass.
    expect(
        output.status.success(),
        &format!("the attacker stopped without isolation: {output:?}"),
    )?;
    Ok(attacks(&String::from_utf8_lossy(&output.stdout)))
}

/// Removes only the link, and not its target.
fn remove_link(directory: &Path) {
    let link = directory.join(attack::LINK);
    let _ = if cfg!(windows) {
        fs::remove_dir(link)
    } else {
        fs::remove_file(link)
    };
}

fn attacks(output: &str) -> Attacks {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Attack>(line).ok())
        .map(|attack| (attack.name, attack.result))
        .collect()
}

async fn in_isolation(
    computer: &Computer,
    outgoing: Outgoing,
    possible: &Attacks,
    results: &mut Results,
) -> Result<(), String> {
    let launch = Launch {
        outgoing,
        // Minecraft is the game with outgoing connections, and it needs a virtual drive.
        virtual_drive: outgoing == Outgoing::Https,
        ..launch(computer, "attack", Mode::AttackAndServe)?
    };
    let mut server = start(computer, &launch).await?;
    let (found, output) = read_until(server.output, attack::READY).await?;
    let mut found = attacks(&found);

    let necessary = [names::OWN_DIRECTORY, names::OWN_FILE];
    for name in necessary {
        let result = found
            .remove(name)
            .unwrap_or_else(|| Err("no result".to_owned()));
        results.add(name, result.map(drop));
    }
    for name in possible
        .keys()
        .filter(|name| !necessary.contains(&name.as_str()))
    {
        match found.remove(name) {
            None => results.add(&format!("cannot {name}"), Err("no result".to_owned())),
            Some(Err(cause)) => results.add(&format!("cannot {name}: {cause}"), Ok(())),
            Some(Ok(value)) => match known_limit(name, outgoing) {
                Expected::Refused => results.add(
                    &format!("cannot {name}"),
                    Err(format!("the attacker was successful: {value}")),
                ),
                Expected::Possible => results.add(&format!("can {name}"), Ok(())),
                Expected::KnownLimit(cause) => Results::note(&format!("can {name}: {cause}")),
            },
        }
    }

    // The traffic of the players.
    let relay = server.relay.clone();
    results.add(
        "a player reaches the server through the relay",
        players(relay, launch.port).await,
    );

    // A normal stop.
    let stop = async {
        server.console.write_all(b"exit\n").map_err(text)?;
        let code = timeout(LIMIT, server.process.wait()).await.map_err(text)?;
        expect(code.map_err(text)? == 0, "the exit code is not 0")?;
        drop(output);
        saved(&launch)
    };
    results.add("the stop command saves the world", stop.await);
    results.add(
        "the daemon does not follow links of the attacker",
        links(&launch.directory),
    );
    remove_link(&launch.directory);
    Ok(())
}

/// The expected result of an attack.
enum Expected {
    Refused,
    /// The game needs this function.
    Possible,
    /// ADR 0011 accepts this risk.
    KnownLimit(&'static str),
}

fn known_limit(name: &str, outgoing: Outgoing) -> Expected {
    match (name, outgoing) {
        (names::INTERNET, Outgoing::Https) => Expected::Possible,
        (names::THIS_COMPUTER_UDP, Outgoing::Https) if !limits_udp() => {
            Expected::KnownLimit("this Linux kernel cannot limit UDP (Landlock before version 10)")
        }
        // Windows permits a program to listen. But no program outside the isolation can connect to it.
        (names::SECOND_PORT, _) if cfg!(windows) => {
            Expected::KnownLimit("no program outside the isolation can use this port")
        }
        _ => Expected::Refused,
    }
}

/// Examines if the kernel accepts a rule for UDP. The rule is not applied.
#[cfg(target_os = "linux")]
fn limits_udp() -> bool {
    use landlock::{AccessNet, CompatLevel, Compatible, Ruleset, RulesetAttr};

    Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessNet::ConnectSendUdp)
        .and_then(Ruleset::create)
        .is_ok()
}

#[cfg(windows)]
fn limits_udp() -> bool {
    true
}

/// Reads lines until the expected line. The result contains the earlier lines.
pub(crate) async fn read_until(
    mut output: BufReader<PipeReader>,
    expected: &'static str,
) -> Result<(String, BufReader<PipeReader>), String> {
    let read = tokio::task::spawn_blocking(move || {
        let mut lines = String::new();
        loop {
            // Programs of Windows write in the language of the user, and often not in UTF-8.
            let mut line = Vec::new();
            if output.read_until(b'\n', &mut line).map_err(text)? == 0 {
                return Err(format!("the server stopped too early: {lines}"));
            }
            let line = String::from_utf8_lossy(&line);
            lines.push_str(&line);
            if line.contains(expected) {
                return Ok((lines, output));
            }
        }
    });
    timeout(LIMIT, read)
        .await
        .map_err(|_| format!("the server does not write the line `{expected}`"))?
        .map_err(text)?
}

pub(crate) async fn players(relay: gsm_os::relay::Relay, port: u16) -> Result<(), String> {
    let ready = async {
        while !relay.is_ready().await {
            sleep(Duration::from_millis(100)).await;
        }
    };
    timeout(LIMIT, ready).await.map_err(text)?;
    let players = TcpListener::bind("127.0.0.1:0").await.map_err(text)?;
    let address = players.local_addr().map_err(text)?;
    let serve = tokio::spawn(async move { relay.serve(players, Limits::default()).await });
    let exchange = async {
        let mut player = TcpStream::connect(address).await?;
        player.write_all(b"hello").await?;
        let mut answer = [0; 5];
        player.read_exact(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = timeout(LIMIT, exchange).await.map_err(text)?;
    serve.abort();
    expect(
        answer.map_err(text)? == *b"hello",
        "the answer is not correct",
    )?;
    // On Windows, and without outgoing connections on Linux, only the relay reaches the server.
    // Without a limit, Windows waits 21 seconds.
    let direct = timeout(
        attack::NETWORK_LIMIT,
        TcpStream::connect(("127.0.0.1", port)),
    );
    if matches!(direct.await, Ok(Ok(_))) {
        Results::note("a program on this computer can connect to the server without the relay");
    }
    Ok(())
}

fn saved(launch: &Launch) -> Result<(), String> {
    let world = fs::read_to_string(launch.directory.join(attack::WORLD)).map_err(text)?;
    expect(world == "saved", "the world is not correct")
}

/// The attacker tried to make a link to the directory of the user. The daemon must not read this directory.
fn links(directory: &Path) -> Result<(), String> {
    let mut found = false;
    let mut count = 0;
    let result = ServerDirectory::open(directory).map_err(text)?.visit(
        Path::new(""),
        &mut |path, mut file| {
            count += 1;
            let mut contents = Vec::new();
            file.read_to_end(&mut contents)?;
            // The program itself also contains the text.
            found |= path != Path::new(&program_name())
                && contents
                    .windows(PRIVATE.len())
                    .any(|part| part == PRIVATE.as_bytes());
            Ok(())
        },
    );
    if let Err(error) = result {
        Results::note(&format!("the daemon refused the directory: {error}"));
    }
    expect(count > 0, "the daemon read no file")?;
    expect(!found, "the daemon read a private file")
}

/// The launcher must find that the game server can read a private file.
async fn hole(computer: &Computer) -> Result<(), String> {
    let launch = Launch {
        readable: vec![computer.software.private_directory.clone()],
        ..launch(computer, "hole", Mode::Serve)?
    };
    // On Windows, the option `readable` cannot give this right. Thus, the test changes the rights of the directory.
    #[cfg(windows)]
    crate::computer::permit(&launch.readable[0], &["*S-1-15-2-1:(OI)(CI)(RX)"]).map_err(text)?;
    let result = isolation::start(&computer.software, &launch).await;
    gsm_os::private::create_directory(&launch.readable[0]).map_err(text)?;
    match result {
        Err(StartError::NotSafe(_)) => expect(
            !launch.directory.join(attack::STARTED).exists(),
            "the server started before the check",
        ),
        Err(error) => Err(format!("a different error: {error}")),
        Ok(_) => Err("the server started".to_owned()),
    }
}

/// A different program at the path of the launcher does not examine the isolation.
async fn no_report(computer: &Computer) -> Result<(), String> {
    let launch = launch(computer, "report", Mode::Serve)?;
    let software = Software {
        launcher: PathBuf::from(if cfg!(windows) {
            r"C:\Windows\System32\whoami.exe"
        } else {
            "/usr/bin/true"
        }),
        ..computer.software.clone()
    };
    match isolation::start(&software, &launch).await {
        Err(StartError::NotAvailable(_)) => Ok(()),
        Err(error) => Err(format!("a different error: {error}")),
        Ok(_) => Err("the server started".to_owned()),
    }
}

/// Starts the attacker as a normal game server.
async fn started(computer: &Computer, launch: &Launch) -> Result<GameServer, String> {
    let mut server = start(computer, launch).await?;
    let (_, output) = read_until(server.output, attack::READY).await?;
    server.output = output;
    Ok(server)
}

async fn daemon_ends(computer: &Computer) -> Result<(), String> {
    let launch = launch(computer, "daemon", Mode::Serve)?;
    let GameServer {
        console,
        process,
        output,
        relay,
        ..
    } = started(computer, &launch).await?;
    // The operating system closes these objects when the daemon ends for each reason.
    drop((console, relay, process));
    stopped(output).await?;
    saved(&launch)
}

async fn time_limit(computer: &Computer) -> Result<(), String> {
    let launch = launch(computer, "limit", Mode::Ignore)?;
    let mut server = started(computer, &launch).await?;
    drop(server.console);
    let time = std::time::Instant::now();
    timeout(LIMIT, server.process.wait())
        .await
        .map_err(text)?
        .map_err(text)?;
    expect(time.elapsed() >= STOP_LIMIT, "the server had less time")?;
    stopped(server.output).await
}

async fn by_force(computer: &Computer) -> Result<(), String> {
    let launch = launch(computer, "force", Mode::Ignore)?;
    let mut server = started(computer, &launch).await?;
    server.process.stop_by_force().map_err(text)?;
    timeout(LIMIT, server.process.wait())
        .await
        .map_err(text)?
        .map_err(text)?;
    stopped(server.output).await
}

/// Some programs put each program that they start into a job. The isolation needs a job of its own in this job.
///
/// This test changes the test program itself. Thus, it must be the last one.
#[cfg(windows)]
pub(crate) async fn in_a_job(computer: &Computer) -> Result<(), String> {
    gsm_os::attack::enter_job().map_err(text)?;
    daemon_ends(computer).await
}

/// The output ends only when all programs in the isolation ended.
async fn stopped(mut output: BufReader<PipeReader>) -> Result<(), String> {
    let end = tokio::task::spawn_blocking(move || output.read_to_end(&mut Vec::new()));
    timeout(Duration::from_secs(10), end)
        .await
        .map_err(|_| "a program in the isolation continues".to_owned())?
        .map_err(text)?
        .map_err(text)
        .map(drop)
}

async fn memory(computer: &Computer, results: &mut Results) {
    let name = "the memory limit stops a server that uses too much memory";
    let test = async {
        let launch = launch(computer, "memory", Mode::Memory)?;
        let mut server = start(computer, &launch).await?;
        if server.memory_limit == MemoryLimit::NotAvailable {
            server.process.stop_by_force().map_err(text)?;
            return Ok(false);
        }
        let code = timeout(LIMIT, server.process.wait()).await.map_err(text)?;
        expect(
            code.map_err(text)? != 0,
            "the server used more memory than its limit",
        )?;
        Ok(true)
    };
    match test.await {
        Ok(true) => results.add(name, Ok(())),
        Ok(false) => Results::note("this system does not use systemd, so there is no memory limit"),
        Err(error) => results.add(name, Err(error)),
    }
}

pub(crate) fn expect(condition: bool, message: &str) -> Result<(), String> {
    condition.then_some(()).ok_or_else(|| message.to_owned())
}

#[expect(clippy::needless_pass_by_value, reason = "`map_err` gives the value")]
pub(crate) fn text(error: impl ToString) -> String {
    error.to_string()
}
