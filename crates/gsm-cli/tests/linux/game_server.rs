//! An artificial game server. It uses the files and the commands of Terraria.

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    net::TcpListener,
    path::Path,
    process::exit,
    thread,
};

/// Reads its settings, and then the console commands. A client that connects gets the number of players.
pub fn run() {
    let arguments: Vec<_> = env::args().skip(1).collect();
    assert_eq!(arguments[0], "-config");
    let text = fs::read_to_string(&arguments[1]).unwrap();
    let settings: BTreeMap<_, _> = text
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    let world = Path::new(settings["world"]);
    if !world.exists() {
        fs::create_dir_all(world.parent().unwrap()).unwrap();
        fs::write(world, "new").unwrap();
    }
    let port: u16 = settings["port"].parse().unwrap();
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    println!(
        "Terraria Server\nWorld: {}",
        fs::read_to_string(world).unwrap()
    );
    let players = settings["maxplayers"].to_owned();
    thread::spawn(move || {
        for client in listener.incoming() {
            // The daemon connects also, to see that the server is ready.
            let _ = client.unwrap().write_all(players.as_bytes());
        }
    });
    for line in io::stdin().lines() {
        let line = line.unwrap();
        match line.split_once(' ').unwrap_or((&line, "")) {
            ("exit", _) => {
                println!("The world is saved.");
                return;
            }
            ("build", text) => {
                fs::write(world, text).unwrap();
                println!("Built: {text}");
            }
            ("password", _) => println!("Password length: {}", settings["password"].len()),
            ("fail", _) => exit(3),
            _ => println!("Invalid command: {line}"),
        }
    }
}
