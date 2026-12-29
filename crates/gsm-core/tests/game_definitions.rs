//! Tests of the format of the game definitions with the two games of the first release.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failure in a test function must stop the test"
)]

use std::{collections::BTreeMap, time::Duration};

use gsm_core::{
    addon::{AccessMethod, compare},
    config::{AddOn, MemoryMib, SettingId, SettingValue},
    game::{
        AccessControl, ConsoleEncoding, GameDefinition, Outgoing, Platform, Program, RelativePath,
        Runtime, Source, StartError, StartInput, StartPlan,
    },
    text::Secret,
};
use toml::{Table, Value};

const MINECRAFT: &str = include_str!("../../gsm-games/games/minecraft-java.toml");
const TERRARIA: &str = include_str!("../../gsm-games/games/terraria.toml");

fn parse(text: &str) -> GameDefinition {
    toml::from_str(text).unwrap()
}

/// Replaces a text that is in the definition, and gives the error.
fn error_after(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    toml::from_str::<GameDefinition>(&text.replace(from, to))
        .expect_err(to)
        .to_string()
}

fn path(path: &str) -> RelativePath {
    path.to_owned().try_into().unwrap()
}

/// The values of a complete server. A test can remove one of them.
struct Values {
    ports: BTreeMap<String, u16>,
    settings: BTreeMap<SettingId, SettingValue>,
    password: Option<Secret>,
    agreement_accepted: bool,
    version: &'static str,
}

impl Values {
    fn new() -> Self {
        Self {
            ports: [("game".to_owned(), 40001)].into(),
            settings: BTreeMap::new(),
            password: Some(Secret::new("tr0ub4dor")),
            agreement_accepted: true,
            version: "26.4.1",
        }
    }

    fn plan(&self, game: &GameDefinition, platform: Platform) -> Result<StartPlan, StartError> {
        game.plan_start(&StartInput {
            platform,
            version: &self.version.parse().unwrap(),
            memory: MemoryMib::try_from(4096).unwrap(),
            settings: &self.settings,
            ports: &self.ports,
            password: self.password.as_ref(),
            agreement_accepted: self.agreement_accepted,
        })
    }
}

#[test]
fn describes_minecraft() {
    let game = parse(MINECRAFT);
    assert_eq!(
        game.source,
        Source::Mojang {
            oldest_version: "1.2.5".parse().unwrap()
        }
    );
    assert_eq!(game.stop.console.as_str(), "stop");
    assert_eq!(game.stop.timeout, Duration::from_mins(2));
    // The software reads UTF-8, but Java on Windows writes a different encoding without these options.
    let encoding = [
        "-Dfile.encoding=UTF-8",
        "-Dstdout.encoding=UTF-8",
        "-Dsun.stdout.encoding=UTF-8",
        "-Dstderr.encoding=UTF-8",
        "-Dsun.stderr.encoding=UTF-8",
    ];
    for (platform, options) in [
        (Platform::Windows, encoding.as_slice()),
        (Platform::Linux, &[]),
    ] {
        let plan = Values::new().plan(&game, platform).unwrap();
        assert_eq!(plan.runtime, Runtime::Java);
        assert_eq!(plan.program, Program::Java);
        let args = [&["-Xmx4096M"], options, &["-jar", "server.jar", "nogui"]].concat();
        assert_eq!(plan.args, args);
        assert_eq!(plan.outgoing, Outgoing::Https);
        assert_eq!(plan.files[&path("eula.txt")].expose(), "eula=true\n");
        assert_eq!(
            plan.files[&path("server.properties")].expose(),
            "difficulty=1\n\
             enable-query=false\n\
             enable-rcon=false\n\
             enforce-whitelist=true\n\
             gamemode=0\n\
             level-name=world\n\
             level-seed=\n\
             management-server-enabled=false\n\
             max-players=20\n\
             motd=A Minecraft Server\n\
             online-mode=true\n\
             server-ip=127.0.0.1\n\
             server-port=40001\n\
             view-distance=10\n\
             white-list=true\n"
        );
        // Java needs more memory than its heap.
        assert_eq!(plan.memory_limit.get(), 4096 + 1024 + 512);
    }
}

#[test]
fn describes_terraria() {
    let game = parse(TERRARIA);
    assert_eq!(
        game.source,
        Source::SteamLibrary {
            app: 105_600,
            exclude: vec![path("Content")],
            version_file: path("TerrariaServer.exe"),
        }
    );
    for (platform, runtime, program, encoding) in [
        (
            Platform::Windows,
            Runtime::Xna,
            "TerrariaServer.exe",
            ConsoleEncoding::Utf16,
        ),
        (
            Platform::Linux,
            Runtime::None,
            "TerrariaServer.bin.x86_64",
            ConsoleEncoding::Utf8,
        ),
    ] {
        let plan = Values::new().plan(&game, platform).unwrap();
        assert_eq!(plan.runtime, runtime);
        assert_eq!(plan.program, Program::File(path(program)));
        assert_eq!(plan.console_encoding, encoding);
        assert_eq!(plan.outgoing, Outgoing::None);
        // This file contains the password. Thus, the test compares the hidden values.
        assert_eq!(
            plan.files[&path("manager-config.txt")],
            Secret::new(
                "autocreate=2\n\
             difficulty=0\n\
             maxplayers=8\n\
             password=tr0ub4dor\n\
             port=40001\n\
             secure=1\n\
             seed=\n\
             upnp=0\n\
             world=worlds/world.wld\n\
             worldname=world\n"
            )
        );
        assert_eq!(plan.memory_limit.get(), 4096);
        // Other programs can see the arguments, and a log can contain the debug output.
        assert!(!format!("{plan:?}").contains("tr0ub4dor"));
    }
}

fn setting(id: &str, value: SettingValue) -> (SettingId, SettingValue) {
    (id.to_owned().try_into().unwrap(), value)
}

#[test]
fn the_settings_of_the_user_are_in_the_files() {
    let number = SettingValue::Number;
    let text = |text: &str| SettingValue::Text(text.to_owned());
    let values = Values {
        settings: [
            setting("max_players", number(4)),
            setting("world_size", text("large")),
            setting("difficulty", text("journey")),
            setting("seed", text("not {password}")),
        ]
        .into(),
        ..Values::new()
    };
    let plan = values.plan(&parse(TERRARIA), Platform::Linux).unwrap();
    let file = plan.files[&path("manager-config.txt")].expose();
    for line in [
        "autocreate=3\n",
        "difficulty=3\n",
        "maxplayers=4\n",
        "seed=not {password}\n",
    ] {
        assert!(file.contains(line), "the file does not contain {line:?}");
    }
}

#[test]
fn does_not_start_with_an_incorrect_setting() {
    for (id, value) in [
        ("max_players", SettingValue::Number(0)),
        ("seed", SettingValue::Text("a\npassword=known".to_owned())),
        ("world_size", SettingValue::Text("2".to_owned())),
    ] {
        let values = Values {
            settings: [setting(id, value)].into(),
            ..Values::new()
        };
        let error = values.plan(&parse(TERRARIA), Platform::Linux).unwrap_err();
        let StartError::SettingNotPermitted { id: found, .. } = error else {
            panic!("{error}");
        };
        assert_eq!(found.as_str(), id);
    }
}

#[test]
fn rejects_an_incorrect_setting_in_the_definition() {
    for (text, from, to, message) in [
        (
            TERRARIA,
            "id = \"seed\"",
            "id = \"difficulty\"",
            "the same `id`",
        ),
        (
            TERRARIA,
            "id = \"seed\"",
            "id = \"sed\"",
            "no setting with the `id` `seed`",
        ),
        (
            TERRARIA,
            "seed = \"{settings.seed}\"\n",
            "",
            "no file contains the setting `seed`",
        ),
        (
            TERRARIA,
            "\"-noupnp\"",
            "\"{settings.seed}\"",
            "as an option",
        ),
        (
            TERRARIA,
            "max = 255, default = 8",
            "max = 7, default = 8",
            "an incorrect default",
        ),
        (
            TERRARIA,
            "default = \"medium\"",
            "default = \"2\"",
            "an incorrect default",
        ),
        (TERRARIA, "id = \"small\"", "id = \"large\"", "two choices"),
        (
            TERRARIA,
            "value = \"3\" },\n]\n\n[[settings]]\nid = \"difficulty\"",
            "value = \"3\\n\" },\n]\n\n[[settings]]\nid = \"difficulty\"",
            "read incorrectly",
        ),
        (
            MINECRAFT,
            "{ online-mode = \"false\" }",
            "{ max-players = \"5\" }",
            "removes a value",
        ),
        (
            MINECRAFT,
            "default = \"A Minecraft Server\"",
            "default = \"Ein schöner Server\"",
            "an incorrect default",
        ),
        (MINECRAFT, "kind = \"text\"", "kind = \"script\"", ""),
    ] {
        let error = error_after(text, from, to);
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn compares_the_two_games_with_the_add_ons() {
    let all = [
        AddOn::Cloudflared,
        AddOn::Tailscale,
        AddOn::Upnp,
        AddOn::PortForwarding,
        AddOn::Dmz,
    ];
    for game in [parse(MINECRAFT), parse(TERRARIA)] {
        let insufficient: Vec<_> = compare(&all.into(), &game.ports)
            .into_iter()
            .filter(|comparison| !comparison.is_sufficient())
            .map(|comparison| comparison.method)
            .collect();
        assert_eq!(insufficient, [AccessMethod::CloudflaredQuickTunnel]);
    }
}

#[test]
fn does_not_start_without_the_agreement() {
    let values = Values {
        agreement_accepted: false,
        ..Values::new()
    };
    assert_eq!(
        values.plan(&parse(MINECRAFT), Platform::Linux),
        Err(StartError::AgreementNotAccepted(
            "https://aka.ms/MinecraftEULA".to_owned()
        ))
    );
    // Terraria has no agreement in its definition.
    assert!(values.plan(&parse(TERRARIA), Platform::Linux).is_ok());
}

#[test]
fn does_not_start_without_a_password() {
    for password in [None, Some(Secret::new(""))] {
        let values = Values {
            password,
            ..Values::new()
        };
        assert_eq!(
            values.plan(&parse(TERRARIA), Platform::Linux),
            Err(StartError::PasswordMissing)
        );
        assert!(values.plan(&parse(MINECRAFT), Platform::Linux).is_ok());
    }
}

#[test]
fn does_not_start_without_a_port_or_on_a_different_system() {
    let values = Values {
        ports: BTreeMap::new(),
        ..Values::new()
    };
    assert_eq!(
        values.plan(&parse(MINECRAFT), Platform::Linux),
        Err(StartError::PortMissing("game".to_owned()))
    );

    let mut table: Table = MINECRAFT.parse().unwrap();
    table["start"].as_table_mut().unwrap().remove("windows");
    let game = table.try_into().unwrap();
    assert_eq!(
        Values::new().plan(&game, Platform::Windows),
        Err(StartError::PlatformNotSupported(Platform::Windows))
    );
}

#[test]
fn a_password_cannot_add_a_line_to_a_file() {
    // A failure shows the name of the case, because no message can contain a password.
    for (case, password) in [
        ("a line end", "hunter\nupnp=1"),
        ("a Windows line end", "hunter\r\nsecure=0"),
        ("a backslash", "hunter\\"),
        ("a space at the start", " hunter"),
        ("a character that is not ASCII", "hünter"),
    ] {
        let values = Values {
            password: Some(Secret::new(password)),
            ..Values::new()
        };
        let error = values
            .plan(&parse(TERRARIA), Platform::Linux)
            .expect_err(case);
        assert_eq!(
            error,
            StartError::ValueNotPermitted {
                file: path("manager-config.txt"),
                name: "password".to_owned()
            },
            "{case}"
        );
        assert!(!format!("{error:?} {error}").contains("nter"), "{case}");
    }
}

/// Lists the path of each table in a definition.
fn tables(value: &Value, path: &[String]) -> Vec<Vec<String>> {
    let children: Vec<(String, &Value)> = match value {
        Value::Table(table) => table
            .iter()
            .map(|(name, value)| (name.clone(), value))
            .collect(),
        Value::Array(array) => array
            .iter()
            .enumerate()
            .map(|(index, value)| (index.to_string(), value))
            .collect(),
        _ => return Vec::new(),
    };
    let inner = children
        .into_iter()
        .flat_map(|(name, value)| tables(value, &[path, &[name]].concat()));
    value
        .is_table()
        .then(|| path.to_vec())
        .into_iter()
        .chain(inner)
        .collect()
}

fn table_at<'a>(value: &'a mut Value, path: &[String]) -> &'a mut Table {
    path.iter()
        .fold(value, |value, segment| match value {
            Value::Array(array) => &mut array[segment.parse::<usize>().unwrap()],
            value => &mut value[segment.as_str()],
        })
        .as_table_mut()
        .unwrap()
}

#[test]
fn rejects_an_unknown_key_in_each_table() {
    for text in [MINECRAFT, TERRARIA] {
        let definition = Value::Table(text.parse().unwrap());
        let paths = tables(&definition, &[]);
        assert!(paths.len() >= 10, "{paths:?}");
        for path in paths {
            let mut changed = definition.clone();
            table_at(&mut changed, &path).insert("unknown".to_owned(), Value::Integer(1));
            assert!(changed.try_into::<GameDefinition>().is_err(), "{path:?}");
        }
    }
}

#[test]
fn only_some_keys_are_optional() {
    let mut definition: Table = MINECRAFT.parse().unwrap();
    // Without settings, no file is necessary.
    definition.remove("settings");
    let values = &mut definition["files"]["server.properties"]["values"];
    let values = values.as_table_mut().unwrap();
    values.retain(|_, value| !value.as_str().unwrap().contains("{settings."));
    let optional: Vec<_> = definition
        .keys()
        .filter(|key| {
            let mut changed = definition.clone();
            changed.remove(*key);
            changed.try_into::<GameDefinition>().is_ok()
        })
        .collect();
    assert_eq!(optional, ["agreement", "files", "outgoing", "versions"]);
}

/// The versions at the limits of the two rules, and one version in each group.
#[test]
fn some_minecraft_versions_have_different_rules() {
    let game = parse(MINECRAFT);
    let normal = Values::new().plan(&game, Platform::Linux).unwrap();
    for (versions, unchecked, corrected) in [
        (["1.2.5", "1.5.2", "1.6.4"], true, false),
        (["1.7.2", "1.12.2", "1.18.1"], false, true),
        (["1.18.2", "1.21.11", "26.4.1"], false, false),
    ] {
        for version in versions {
            let values = Values {
                version,
                ..Values::new()
            };
            let plan = values.plan(&game, Platform::Linux).unwrap();
            let settings = plan.files[&path("server.properties")].expose();
            if unchecked {
                assert_eq!(settings.lines().count(), 15, "{settings}");
                assert!(settings.contains("online-mode=false\n"), "{version}");
                assert!(settings.contains("white-list=true\n"), "{version}");
                assert!(settings.contains("server-port=40001\n"), "{version}");
            } else {
                assert_eq!(
                    plan.files[&path("server.properties")],
                    normal.files[&path("server.properties")]
                );
            }
            let (access, outgoing) = if unchecked {
                (AccessControl::UncheckedAllowlist, Outgoing::None)
            } else {
                (AccessControl::Allowlist, Outgoing::Https)
            };
            assert_eq!(plan.outgoing, outgoing, "{version}");
            assert_eq!(
                game.access_of(&version.parse().unwrap()),
                access,
                "{version}"
            );

            let normal_args = ["-Xmx4096M", "-jar", "server.jar", "nogui"];
            assert!(plan.args.ends_with(&normal_args.map(str::to_owned)));
            assert_eq!(plan.args.len(), if corrected { 6 } else { 4 }, "{version}");
            let log = plan.files.get(&path("manager-log4j2.xml"));
            assert_eq!(log.is_some(), corrected, "{version}");
            if let Some(log) = log {
                assert_eq!(plan.args[0], "-Dlog4j.configurationFile=manager-log4j2.xml");
                assert_eq!(log.expose().matches("%msg{nolookups}").count(), 2);
                assert!(
                    log.expose()
                        .contains(r#"regex="(?s).*\$\{.*" onMatch="DENY""#)
                );
            }
        }
    }
}

#[test]
fn rejects_an_incorrect_version_rule() {
    let rule = "from = \"1.2.5\"\nto = \"1.6.4\"";
    for (from, to, message) in [
        (rule, "from = \"1.6.4\"\nto = \"1.2.5\"", "no version"),
        (
            "access = \"unchecked-allowlist\"",
            "access = \"password\"",
            "is not correct",
        ),
        (
            "{ online-mode = \"false\" }",
            "{ server-port = \"25565\" }",
            "removes a value",
        ),
        (
            "format = \"properties\"\nvalues = { online-mode = \"false\" }",
            "format = \"text\"\ntext = \"\"",
            "removes a value",
        ),
        (
            "{ online-mode = \"false\" }",
            "{ query-port = \"{ports.query}\" }",
            "no port",
        ),
        (
            "args = [\"-Dlog4j.",
            "args = [\"{password}\", \"-Dlog4j.",
            "other programs",
        ),
        ("outgoing = \"none\"", "outgoing = \"all\"", ""),
    ] {
        let error = error_after(MINECRAFT, from, to);
        assert!(error.contains(message), "{error}");
    }
    // The password of Terraria must stay.
    let rule = "[[versions]]\nfrom='1'\nto='2'\n[versions.files.'manager-config.txt']\nformat='properties'\nvalues={password='a'}";
    let error = toml::from_str::<GameDefinition>(&format!("{TERRARIA}{rule}"));
    assert!(error.unwrap_err().to_string().contains("removes a value"));
}

#[test]
fn the_default_is_no_outgoing_connection() {
    let game = parse(&MINECRAFT.replace("outgoing = \"https\"\n", ""));
    assert_eq!(game.outgoing, Outgoing::None);
}

#[test]
fn rejects_a_definition_that_opens_the_server() {
    let error = error_after(TERRARIA, "password = \"{password}\"\n", "");
    assert!(error.contains("would accept each player"), "{error}");
    let error = error_after(TERRARIA, "\"-noupnp\"", "\"-pass\", \"{password}\"");
    assert!(error.contains("other programs can see"), "{error}");
    let error = error_after(TERRARIA, "access = \"password\"", "access = \"allowlist\"");
    assert!(error.contains("`access` is not `password`"), "{error}");
    error_after(TERRARIA, "access = \"password\"", "access = \"none\"");
    let error = error_after(
        MINECRAFT,
        "access = \"allowlist\"",
        "access = \"unchecked-allowlist\"",
    );
    assert!(error.contains("only for some versions"), "{error}");
}

#[test]
fn rejects_a_definition_with_an_incorrect_value() {
    for (text, from, to) in [
        (MINECRAFT, "\"mojang\"", "\"script\""),
        (MINECRAFT, "\"1.2.5\" }", "\"latest\" }"),
        (MINECRAFT, "\"{java}\"", "\"java\""),
        (MINECRAFT, "runtime = \"java\"", "runtime = \"none\""),
        (MINECRAFT, "{memory_mib}", "{env.HOME}"),
        (MINECRAFT, "{ports.game}", "{ports.rcon}"),
        (MINECRAFT, "port = \"game\"", "port = \"web\""),
        (MINECRAFT, "\"tcp\"", "\"sctp\""),
        (MINECRAFT, "25565", "0"),
        (MINECRAFT, "25565", "443"),
        (MINECRAFT, "25565", "65536"),
        (MINECRAFT, "[\"world\"]", "[]"),
        (MINECRAFT, "[\"world\"]", "[\"../world\"]"),
        (MINECRAFT, "\"server.properties\"", "\"/etc/passwd\""),
        (MINECRAFT, "https://aka", "http://aka"),
        (MINECRAFT, "timeout_seconds = 120", "timeout_seconds = 0"),
        (MINECRAFT, "console = \"stop\"", "console = \"save\\nstop\""),
        (
            MINECRAFT,
            "[[ports]]",
            "[[ports]]\nid='game'\nprotocol='udp'\ndefault=1\n[[ports]]",
        ),
        (TERRARIA, "TerrariaServer.exe", "C:/Windows/cmd.exe"),
        (TERRARIA, "TerrariaServer.exe", "../cmd.exe"),
        (TERRARIA, "105600", "\"105600\""),
        (TERRARIA, "[\"Content\"]", "[\"../..\"]"),
        (
            TERRARIA,
            "file = \"TerrariaServer.exe\"",
            "file = \"C:/a.exe\"",
        ),
        (TERRARIA, "\"utf-16\"", "\"latin-1\""),
    ] {
        error_after(text, from, to);
    }
}
