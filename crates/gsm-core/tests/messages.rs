//! Tests of the messages between the daemon and its clients.
#![allow(
    clippy::unwrap_used,
    reason = "a failure in a test function must stop the test"
)]

use gsm_core::{
    addon::{AccessMethod, Protocol},
    config::{Access, AddOn, GameId, ServerName, resolve},
    dependency::{Dependency, InstallationMethod, InstallationStart},
    game::{AccessControl, GameDefinition, Port},
    message::{
        ActiveAddOn, AddOnState, BackupSummary, Command, ConfigEntry, DaemonMessage, DecodeError,
        EncodeError, Event, GameSummary, MAX_LOG_LINES, MAX_MESSAGE_BYTES, Message,
        PROTOCOL_VERSION, PlayerSteps, Removal, Reply, Request, ServerSummary, UpdateState,
        UpdateStatus, VersionSummary, decode, encode,
    },
    server::{Failure, Selection, Status},
    text::{LogLine, Secret},
};
use serde_json::{Value, json};

fn server() -> ServerName {
    "survival".to_owned().try_into().unwrap()
}

fn game() -> GameId {
    "minecraft-java".to_owned().try_into().unwrap()
}

/// One example of each command.
fn commands() -> Vec<Command> {
    let server = server();
    let method = AccessMethod::CloudflaredHostname;
    let dependency = Dependency::Java { version: 25 };
    let selection = Selection {
        version: Some("1.6.4".parse().unwrap()),
        accepts_unchecked_players: true,
    };
    vec![
        Command::ShowDaemon,
        Command::StopDaemon,
        Command::ListGames,
        Command::ListVersions { game: game() },
        Command::ListServers,
        Command::CreateServer {
            server: server.clone(),
            game: game(),
        },
        Command::AcceptAgreement {
            server: server.clone(),
            agreement: "https://aka.ms/MinecraftEULA".to_owned(),
        },
        Command::InstallServer {
            server: server.clone(),
            selection: selection.clone(),
        },
        Command::StartServer {
            server: server.clone(),
        },
        Command::StopServer {
            server: server.clone(),
        },
        Command::StopServerByForce {
            server: server.clone(),
        },
        Command::UpdateServer {
            server: server.clone(),
            selection,
        },
        Command::RemoveServer(Removal::confirm(server.clone(), "survival").unwrap()),
        Command::SendToConsole {
            server: server.clone(),
            line: "say hello".parse().unwrap(),
        },
        Command::ReadLog {
            server: server.clone(),
        },
        Command::ShowPassword {
            server: server.clone(),
        },
        Command::RenewPassword {
            server: server.clone(),
        },
        Command::BackUpServer {
            server: server.clone(),
        },
        Command::ListBackups {
            server: server.clone(),
        },
        Command::RestoreBackup {
            server: server.clone(),
            backup: 1_767_000_000_000,
        },
        Command::ShowConfig,
        Command::SetConfigValue {
            key: "addons.selected".to_owned(),
            value: vec!["cloudflared"].into(),
        },
        Command::ResetConfigValue {
            key: "addons.selected".to_owned(),
        },
        Command::ListAddOns,
        Command::CompareAddOns { game: game() },
        Command::StartAddOn {
            server: server.clone(),
            method,
        },
        Command::StopAddOn {
            server: server.clone(),
            method,
        },
        Command::ShowPlayerSteps { server, method },
        Command::ListInstallationMethods { dependency },
        Command::StartInstallation {
            dependency,
            method: "winget".to_owned(),
        },
        Command::ShowUpdateStatus,
        Command::CheckForUpdate,
        Command::PrepareUpdate,
    ]
}

fn requests() -> Vec<Request> {
    let commands = commands().into_iter();
    commands.map(|command| Request { id: 7, command }).collect()
}

fn minecraft() -> GameDefinition {
    toml::from_str(include_str!("../../gsm-games/games/minecraft-java.toml")).unwrap()
}

fn summary(status: Status) -> ServerSummary {
    ServerSummary {
        server: server(),
        game: game(),
        status,
        version: Some("26.4.1".parse().unwrap()),
        access_control: Some(AccessControl::Allowlist),
        access: Access::LocalNetwork,
        port: 25565.try_into().unwrap(),
        missing_agreement: minecraft().agreement,
        missing_dependency: Some(Dependency::Java { version: 25 }),
    }
}

fn active_add_on() -> ActiveAddOn {
    ActiveAddOn {
        server: server(),
        method: AccessMethod::Upnp,
        state: AddOnState::Operating {
            address: "203.0.113.7:25565".to_owned(),
        },
    }
}

fn update() -> UpdateStatus {
    UpdateStatus {
        installed: "0.4.1".to_owned(),
        state: UpdateState::Available {
            version: "0.4.2".to_owned(),
        },
    }
}

/// One example of each reply.
fn replies() -> Vec<Reply> {
    let failure = Failure::UnexpectedExit { code: Some(1) };
    let voice = Port {
        id: "voice".to_owned(),
        protocol: Protocol::Udp,
        default: 24454.try_into().unwrap(),
    };
    let config = resolve(Vec::new(), &[]).unwrap();
    let installation = InstallationMethod {
        id: "pacman".to_owned(),
        source: "The package repository of Arch Linux".to_owned(),
        publisher: "Arch Linux".to_owned(),
        version: None,
        needs_administrator: true,
        updated_by: "pacman".to_owned(),
        recommended: true,
        start: InstallationStart::User {
            command: "sudo pacman -S cloudflared".to_owned(),
        },
    };
    vec![
        Reply::Accepted,
        Reply::Daemon {
            version: "0.4.1".to_owned(),
        },
        Reply::Games(vec![GameSummary::from(&minecraft())]),
        Reply::Versions(vec![VersionSummary {
            version: "1.6.4".parse().unwrap(),
            access_control: AccessControl::UncheckedAllowlist,
        }]),
        Reply::Servers {
            servers: vec![
                summary(Status::Stopping { overdue: true }),
                summary(Status::Failed {
                    failure,
                    starts_again: true,
                }),
            ],
            problem: Some("User/a.conf:1: `servers.a.port`: use a different port".to_owned()),
        },
        Reply::Log(vec![LogLine::from("Done!".to_owned())]),
        Reply::Password(Secret::new("tr0ub4dor")),
        Reply::Backups(vec![BackupSummary {
            backup: 1_767_000_000_000,
            version: "26.4.1".parse().unwrap(),
            bytes: 1,
            path: "/backups/survival/1767000000000_26.4.1.zip".to_owned(),
        }]),
        Reply::Config(config.entries().iter().map(ConfigEntry::from).collect()),
        Reply::AddOns {
            methods: AccessMethod::ALL.to_vec(),
            active: vec![active_add_on()],
        },
        Reply::Comparisons(vec![AccessMethod::Tailscale.compare(&[voice])]),
        Reply::PlayerSteps(PlayerSteps {
            address: "play.example.com".to_owned(),
            steps: vec!["Start the game.".to_owned()],
        }),
        Reply::InstallationMethods {
            methods: vec![installation],
            problems: vec!["There is no connection.".to_owned()],
        },
        Reply::Update(update()),
    ]
}

/// One example of each event.
fn events() -> Vec<Event> {
    vec![
        Event::ServerChanged(summary(Status::Operating)),
        Event::ServerRemoved { server: server() },
        Event::ServerProblem {
            server: server(),
            message: "The disk is full.".to_owned(),
        },
        Event::ServerNotice {
            server: server(),
            message: "The server has the newest version.".to_owned(),
        },
        Event::Progress {
            server: server(),
            done: 1,
            total: None,
        },
        Event::LogLine {
            server: server(),
            line: LogLine::from("Done!".to_owned()),
        },
        Event::AddOnChanged(active_add_on()),
        Event::InstallationEnded {
            dependency: Dependency::Xna,
            problem: None,
        },
        Event::UpdateChanged(update()),
    ]
}

fn daemon_messages() -> Vec<DaemonMessage> {
    let refusal = DaemonMessage::Refusal {
        id: 7,
        message: "The server operates.".to_owned(),
    };
    replies()
        .into_iter()
        .map(|reply| DaemonMessage::Reply { id: 7, reply })
        .chain(events().into_iter().map(DaemonMessage::Event))
        .chain([refusal])
        .collect()
}

fn json(message: &impl Message) -> Value {
    serde_json::from_slice(&encode(message).unwrap()).unwrap()
}

/// Decodes a request with this command.
fn decode_command(command: &Value) -> Result<Request, DecodeError> {
    let message = json!({ "id": 1, "command": command });
    decode(
        json!({ "protocol": PROTOCOL_VERSION, "message": message })
            .to_string()
            .as_bytes(),
    )
}

/// Makes one copy of the value for each JSON object in it, with an unknown field in this object.
fn with_unknown_field(value: &Value) -> Vec<Value> {
    fn replace<K: Clone>(
        children: impl Iterator<Item = (K, Value)>,
        make: impl Fn(K, Value) -> Value,
    ) -> Vec<Value> {
        children
            .flat_map(|(key, child)| {
                let changed = with_unknown_field(&child).into_iter();
                changed
                    .map(|child| make(key.clone(), child))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
    match value {
        Value::Object(object) => {
            let mut changed = object.clone();
            changed.insert("unknown".to_owned(), json!(1));
            let inner = replace(object.clone().into_iter(), |key, child| {
                let mut changed = object.clone();
                changed.insert(key, child);
                changed.into()
            });
            [vec![changed.into()], inner].concat()
        }
        Value::Array(array) => replace(array.iter().cloned().enumerate(), |index, child| {
            let mut changed = array.clone();
            changed[index] = child;
            changed.into()
        }),
        _ => Vec::new(),
    }
}

fn check_strict<T: Message + PartialEq + std::fmt::Debug>(messages: Vec<T>) {
    for message in messages {
        let bytes = encode(&message).unwrap();
        assert_eq!(decode::<T>(&bytes).unwrap(), message);

        let changed = with_unknown_field(&json(&message));
        assert!(changed.len() >= 2, "{message:?}");
        // The JSON text can contain a password, but the debug output hides it.
        for (index, value) in changed.iter().enumerate() {
            let result = decode::<T>(value.to_string().as_bytes());
            assert!(
                matches!(result, Err(DecodeError::NotPermitted(_))),
                "change {index} of {message:?}"
            );
        }
    }
}

#[test]
fn each_request_has_a_strict_format() {
    check_strict(requests());
}

#[test]
fn each_daemon_message_has_a_strict_format() {
    check_strict(daemon_messages());
}

#[test]
fn the_json_format_is_stable() {
    let protocol = PROTOCOL_VERSION;
    let request = Request {
        id: 7,
        command: Command::StartServer { server: server() },
    };
    assert_eq!(
        json(&request),
        json!({
            "protocol": protocol,
            "message": { "id": 7, "command": { "start-server": { "server": "survival" } } },
        })
    );
    let event = DaemonMessage::Event(Event::ServerChanged(ServerSummary {
        server: server(),
        game: game(),
        status: Status::Failed {
            failure: Failure::StartTimeLimit,
            starts_again: false,
        },
        version: None,
        access_control: None,
        access: Access::ThisComputer,
        port: 25565.try_into().unwrap(),
        missing_agreement: None,
        missing_dependency: Some(Dependency::Java { version: 25 }),
    }));
    assert_eq!(
        json(&event),
        json!({
            "protocol": protocol,
            "message": { "event": { "server-changed": {
                "server": "survival",
                "game": "minecraft-java",
                "status": { "failed": { "failure": "start-time-limit", "starts_again": false } },
                "version": null,
                "access_control": null,
                "access": "this-computer",
                "port": 25565,
                "missing_agreement": null,
                "missing_dependency": { "java": { "version": 25 } },
            } } },
        })
    );
}

#[test]
fn rejects_a_different_version_also_with_unknown_fields() {
    for version in [0, PROTOCOL_VERSION + 1] {
        let bytes = json!({ "protocol": version, "message": "new", "more": 1 }).to_string();
        let error = decode::<Request>(bytes.as_bytes()).unwrap_err();
        assert!(matches!(error, DecodeError::DifferentVersion(received) if received == version));
    }
}

#[test]
fn rejects_bytes_that_are_not_one_message() {
    let bytes = encode(&requests()[0]).unwrap();
    for end in 0..bytes.len() {
        assert!(decode::<Request>(&bytes[..end]).is_err(), "{end}");
    }
    let two = [bytes.as_slice(), bytes.as_slice()].concat();
    assert!(decode::<Request>(&two).is_err());
    // A daemon message is not a request.
    let bytes = encode(&daemon_messages()[0]).unwrap();
    assert!(decode::<Request>(&bytes).is_err());
}

#[test]
fn rejects_very_deep_data() {
    let deep = [vec![b'['; 100_000], vec![b']'; 100_000]].concat();
    assert!(decode::<Request>(&deep).is_err());
    let value = String::from_utf8(deep).unwrap();
    let bytes = format!(
        r#"{{"protocol":{PROTOCOL_VERSION},"message":{{"id":1,"command":
           {{"set-config-value":{{"key":"a","value":{value}}}}}}}}}"#
    );
    assert!(decode::<Request>(bytes.as_bytes()).is_err());
}

#[test]
fn rejects_a_command_with_an_unsafe_value() {
    for command in [
        json!({ "start-server": { "server": "../survival" } }),
        json!({ "start-server": { "server": "con" } }),
        json!({ "start-server": {} }),
        json!({ "start-server": { "server": "a" }, "stop-server": { "server": "a" } }),
        json!({ "send-to-console": { "server": "a", "line": "say hello\nstop" } }),
        json!({ "compare-add-ons": { "game": "../a" } }),
        json!({ "install-server": { "server": "a", "selection":
            { "version": "../a", "accepts_unchecked_players": false } } }),
        json!({ "restore-backup": { "server": "a", "backup": "../a" } }),
        json!({ "start-add-on": { "server": "a", "method": "funnel" } }),
        json!({ "start-installation": { "dependency": "steam", "method": "winget" } }),
        json!("format-disk"),
    ] {
        let result = decode_command(&command);
        assert!(
            matches!(result, Err(DecodeError::NotPermitted(_))),
            "{command}"
        );
    }
}

#[test]
fn removes_a_server_only_with_its_name() {
    let removal = |confirmation: Value| {
        decode_command(
            &json!({ "remove-server": { "server": "survival", "confirmation": confirmation } }),
        )
    };
    assert!(removal(json!("survival")).is_ok());
    for confirmation in ["", "Survival", "survival ", "creative", "yes"] {
        assert!(removal(json!(confirmation)).is_err(), "{confirmation}");
    }
    assert!(removal(Value::Null).is_err());
    assert!(decode_command(&json!({ "remove-server": { "server": "survival" } })).is_err());
}

#[test]
fn a_password_is_only_in_its_own_message() {
    let messages = daemon_messages();
    assert!(!format!("{messages:?}").contains("tr0ub4dor"));
    let with_password: Vec<_> = messages
        .iter()
        .filter(|message| json(*message).to_string().contains("tr0ub4dor"))
        .collect();
    assert!(matches!(
        with_password[..],
        [DaemonMessage::Reply {
            reply: Reply::Password(_),
            ..
        }]
    ));
}

#[test]
fn the_longest_log_fits_into_one_message() {
    // Four bytes are the maximum for one character. JSON writes two bytes for `"` and `\`.
    for character in ["\u{10ffff}", "\"", "\\"] {
        let line = LogLine::from(character.repeat(LogLine::MAX_CHARS * 2));
        let reply = Reply::Log(vec![line; MAX_LOG_LINES]);
        assert!(
            encode(&DaemonMessage::Reply {
                id: u32::MAX,
                reply
            })
            .is_ok()
        );
    }
}

#[test]
fn a_message_has_a_maximum_size() {
    let message = |length| DaemonMessage::Refusal {
        id: 1,
        message: "a".repeat(length),
    };
    let overhead = encode(&message(0)).unwrap().len();
    let largest = message(MAX_MESSAGE_BYTES - overhead);
    let bytes = encode(&largest).unwrap();
    assert_eq!(decode::<DaemonMessage>(&bytes).unwrap(), largest);
    assert!(matches!(
        encode(&message(MAX_MESSAGE_BYTES - overhead + 1)),
        Err(EncodeError::TooLarge)
    ));
    let too_large = [bytes.as_slice(), b" "].concat();
    assert!(matches!(
        decode::<DaemonMessage>(&too_large),
        Err(DecodeError::TooLarge)
    ));
}

#[test]
fn the_configuration_shows_the_source_of_each_value() {
    let config = resolve(Vec::new(), &[]).unwrap();
    let entries: Vec<_> = config.entries().iter().map(ConfigEntry::from).collect();
    let add_ons = entries.iter().find(|entry| entry.key == "addons.selected");
    let add_ons = add_ons.unwrap();
    assert_eq!(add_ons.source, "default");
    assert_eq!(
        add_ons.value,
        toml::Value::try_from([AddOn::Cloudflared]).unwrap()
    );
}
