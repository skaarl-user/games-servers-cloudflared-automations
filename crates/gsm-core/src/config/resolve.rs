use std::{collections::BTreeMap, fmt, fmt::Write as _};

use serde::Deserialize;
use toml::{
    Table, Value,
    de::{DeTable, DeValue, ValueDeserializer},
};

use super::{
    Config, ConfigError, Key,
    key::{insert, leaves},
    place::Place,
    settings::{PartialConfig, Problem, complete},
};
use crate::game::GameDefinition;

/// A configuration directory. A later layer replaces the values of an earlier layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// The directory for all users of the computer.
    Computer,
    /// The directory of the current user.
    User,
}

/// One override file, as the caller read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The directory that contains the file.
    pub layer: Layer,
    /// The path in the directory, with the separator `/`.
    pub relative_path: String,
    /// The path that the messages show to the user.
    pub display_path: String,
    /// The contents.
    pub text: String,
}

/// The origin of a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The program itself.
    Default,
    /// An override file.
    File {
        /// The path of the file.
        path: String,
        /// The line of the value. The first line is 1.
        line: usize,
    },
}

impl fmt::Display for Source {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => formatter.write_str("default"),
            Self::File { path, line } => write!(formatter, "{path}:{line}"),
        }
    }
}

/// One value of the final configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The full name of the value.
    pub key: Key,
    /// The value.
    pub value: Value,
    /// The origin of the value.
    pub source: Source,
}

/// The final configuration, with the source of each value.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    config: Config,
    entries: Vec<Entry>,
}

impl Resolved {
    /// The final configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// All values, in the order of their names.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Writes the configuration in the TOML format.
    ///
    /// With `sources`, a comment after each value shows its source.
    #[must_use]
    pub fn to_toml(&self, sources: bool) -> String {
        let mut tables: BTreeMap<&[String], Vec<String>> = BTreeMap::new();
        for entry in &self.entries {
            let (table, name) = entry.key.split_last();
            let mut line = format!("{name} = {}", entry.value);
            if sources {
                // A write to a `String` cannot fail.
                let _ = write!(line, "  # {}", entry.source);
            }
            tables.entry(table).or_default().push(line);
        }
        tables
            .into_iter()
            .map(|(table, lines)| format!("[{}]\n{}\n", table.join("."), lines.join("\n")))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Combines the defaults with the override files.
///
/// The function sorts the files. Thus, the caller can supply them in any order.
/// `games` supplies the settings of each game and their defaults.
///
/// # Errors
///
/// Returns all errors that it found in the files. The software must not start a game server then.
pub fn resolve(
    files: Vec<SourceFile>,
    games: &[GameDefinition],
) -> Result<Resolved, Vec<ConfigError>> {
    let mut errors = Vec::new();
    let mut placed = Vec::new();
    for file in files {
        match Place::parse(&file.relative_path) {
            Ok(place) => placed.push((file.layer, place, file)),
            Err(message) => errors.push(file_error(&file, message)),
        }
    }
    placed.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));

    let mut values = BTreeMap::new();
    for (_, place, file) in &placed {
        match read(file, &place.table()) {
            Ok(entries) => {
                values.extend(entries.into_iter().map(|entry| (entry.key.clone(), entry)));
            }
            Err(new_errors) => errors.extend(new_errors),
        }
    }
    if errors.is_empty() {
        finish(&values, games)
    } else {
        Err(errors)
    }
}

/// Reads the values of one file, and examines each value.
fn read(file: &SourceFile, table: &Key) -> Result<Vec<Entry>, Vec<ConfigError>> {
    // An unknown module or feature is an error of the path, not of a value.
    check(table, Value::Table(Table::new())).map_err(|message| vec![file_error(file, message)])?;

    let document = DeTable::parse(&file.text).map_err(|error| {
        vec![ConfigError {
            line: error.span().map(|span| line_of(&file.text, span.start)),
            ..file_error(file, error.message().to_owned())
        }]
    })?;

    let mut entries = Vec::new();
    let mut errors = Vec::new();
    for (key, offset, value) in located_leaves(document.into_inner(), table) {
        let line = line_of(&file.text, offset);
        match value.and_then(|value| check(&key, value.clone()).map(|()| value)) {
            Ok(value) => {
                let path = file.display_path.clone();
                let source = Source::File { path, line };
                entries.push(Entry { key, value, source });
            }
            Err(message) => errors.push(ConfigError {
                line: Some(line),
                key: Some(key),
                ..file_error(file, message)
            }),
        }
    }
    if errors.is_empty() {
        Ok(entries)
    } else {
        Err(errors)
    }
}

/// Makes the final configuration from the values of all files.
fn finish(
    values: &BTreeMap<Key, Entry>,
    games: &[GameDefinition],
) -> Result<Resolved, Vec<ConfigError>> {
    let mut table = Table::new();
    for entry in values.values() {
        insert(&mut table, entry.key.segments(), entry.value.clone());
    }
    let partial = PartialConfig::deserialize(table)
        .map_err(|error| vec![general_error(error.message().to_owned())])?;
    let config = complete(partial, games).map_err(|problems| {
        let problems = problems.into_iter();
        problems
            .map(|problem| locate(problem, values))
            .collect::<Vec<_>>()
    })?;

    // The entries come from the final configuration. Thus, they show the values that the software uses.
    let table = Table::try_from(&config).map_err(|error| vec![general_error(error.to_string())])?;
    let entries = leaves(table, &Key::new(Vec::new()))
        .into_iter()
        .map(|(key, value)| {
            let source = values
                .get(&key)
                .map_or(Source::Default, |entry| entry.source.clone());
            Entry { key, value, source }
        })
        .collect();
    Ok(Resolved { config, entries })
}

/// Examines one value as if it were the only value in the configuration.
fn check(key: &Key, value: Value) -> Result<(), String> {
    let mut table = Table::new();
    insert(&mut table, key.segments(), value);
    PartialConfig::deserialize(table)
        .map(drop)
        .map_err(|error| error.message().to_owned())
}

/// Lists all values of a document with their full names and their positions.
///
/// The list also contains each empty table. If not, an incorrect name of an empty table gives no error.
fn located_leaves(table: DeTable<'_>, parent: &Key) -> Vec<(Key, usize, Result<Value, String>)> {
    table
        .into_iter()
        .flat_map(|(name, value)| {
            let key = parent.child(name.get_ref());
            match value.get_ref() {
                DeValue::Table(inner) if !inner.is_empty() => located_leaves(inner.clone(), &key),
                _ => {
                    let value = Value::deserialize(ValueDeserializer::from(value))
                        .map_err(|error| error.message().to_owned());
                    vec![(key, name.span().start, value)]
                }
            }
        })
        .collect()
}

fn line_of(text: &str, offset: usize) -> usize {
    let line_ends = text.bytes().take(offset).filter(|byte| *byte == b'\n');
    line_ends.count() + 1
}

fn general_error(message: String) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        key: None,
        message,
    }
}

fn file_error(file: &SourceFile, message: String) -> ConfigError {
    ConfigError {
        file: Some(file.display_path.clone()),
        ..general_error(message)
    }
}

/// Finds the location of a problem.
///
/// If no file sets the value, the location is the last file that sets a value in the same table.
fn locate(problem: Problem, values: &BTreeMap<Key, Entry>) -> ConfigError {
    let key = Key::new(problem.key);
    let source = |entry: &Entry| match &entry.source {
        Source::File { path, line } => Some((path.clone(), *line)),
        Source::Default => None,
    };
    let (file, line) = if let Some((file, line)) = values.get(&key).and_then(source) {
        (Some(file), Some(line))
    } else {
        let (table, _) = key.split_last();
        let mut others = values
            .values()
            .rev()
            .filter(|entry| entry.key.segments().starts_with(table));
        (others.find_map(source).map(|(file, _)| file), None)
    };
    ConfigError {
        file,
        line,
        key: Some(key),
        message: problem.message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Access, AddOn, Channel, Dns, LogLevel, SettingValue};

    /// The two games of the first release.
    fn resolve(files: Vec<SourceFile>) -> Result<Resolved, Vec<ConfigError>> {
        let games = [
            include_str!("../../../gsm-games/games/minecraft-java.toml"),
            include_str!("../../../gsm-games/games/terraria.toml"),
        ];
        super::resolve(files, &games.map(|game| toml::from_str(game).unwrap()))
    }

    fn file(layer: Layer, relative_path: &str, text: &str) -> SourceFile {
        SourceFile {
            layer,
            relative_path: relative_path.to_owned(),
            display_path: format!("{layer:?}/{relative_path}"),
            text: text.to_owned(),
        }
    }

    fn user(relative_path: &str, text: &str) -> SourceFile {
        file(Layer::User, relative_path, text)
    }

    fn errors(files: Vec<SourceFile>) -> Vec<String> {
        let errors = resolve(files).unwrap_err();
        errors.iter().map(ToString::to_string).collect()
    }

    fn source(resolved: &Resolved, key: &str) -> String {
        let entries = resolved.entries().iter();
        let mut found = entries.filter(|entry| entry.key.to_string() == key);
        found.next().unwrap().source.to_string()
    }

    #[test]
    fn the_defaults_are_safe() {
        let resolved = resolve(Vec::new()).unwrap();
        let config = resolved.config();
        assert!(!config.daemon.start_with_system);
        assert_eq!(config.network.dns, Dns::Quad9);
        assert_eq!(config.updates.channel, Channel::Stable);
        assert_eq!(config.addons.selected, [AddOn::Cloudflared].into());
        assert!(config.servers.is_empty());
        assert!(
            resolved
                .entries()
                .iter()
                .all(|entry| entry.source == Source::Default)
        );
    }

    #[test]
    fn the_last_file_wins_in_each_order_of_the_input() {
        let files = [
            file(Layer::Computer, "daemon.d/99-z.conf", "log_level = 'error'"),
            user("daemon.d/10-a.conf", "log_level = 'warn'"),
            user("daemon.d/50-b.conf", "\nlog_level = 'trace'"),
        ];
        let reversed = files.iter().rev().cloned().collect();
        for input in [files.to_vec(), reversed] {
            let resolved = resolve(input).unwrap();
            assert_eq!(resolved.config().daemon.log_level, LogLevel::Trace);
            assert_eq!(
                source(&resolved, "daemon.log_level"),
                "User/daemon.d/50-b.conf:2"
            );
        }
    }

    #[test]
    fn a_file_replaces_only_its_own_values() {
        let resolved = resolve(vec![
            file(
                Layer::Computer,
                "daemon.d/10-a.conf",
                "start_with_system = true\nlog_level = 'warn'",
            ),
            user("daemon.d/50-b.conf", "log_level = 'debug'"),
        ])
        .unwrap();
        assert!(resolved.config().daemon.start_with_system);
        assert_eq!(
            source(&resolved, "daemon.start_with_system"),
            "Computer/daemon.d/10-a.conf:1"
        );
        assert_eq!(
            source(&resolved, "daemon.log_level"),
            "User/daemon.d/50-b.conf:1"
        );
        assert_eq!(source(&resolved, "network.dns"), "default");
    }

    #[test]
    fn a_list_replaces_the_earlier_list() {
        let resolved = resolve(vec![
            file(
                Layer::Computer,
                "addons.d/10-installer.conf",
                "selected = ['cloudflared', 'upnp']",
            ),
            user("addons.d/50-gui.conf", "selected = ['tailscale']"),
        ])
        .unwrap();
        assert_eq!(resolved.config().addons.selected, [AddOn::Tailscale].into());
    }

    #[test]
    fn an_empty_list_clears_the_default_add_on() {
        let resolved = resolve(vec![user("addons.d/50-gui.conf", "selected = []")]).unwrap();
        assert!(resolved.config().addons.selected.is_empty());
    }

    #[test]
    fn a_feature_file_and_a_table_in_a_module_file_are_equal() {
        let resolved = resolve(vec![
            file(
                Layer::Computer,
                "servers.d/10-a.conf",
                "[survival]\ngame = 'terraria'\nmemory_mib = 1024",
            ),
            file(
                Layer::Computer,
                "servers.d/survival.d/05-b.conf",
                "memory_mib = 4096",
            ),
            user("servers.d/99-c.conf", "survival.access = 'local-network'"),
        ])
        .unwrap();
        let (name, server) = resolved.config().servers.iter().next().unwrap();
        assert_eq!(name.as_str(), "survival");
        assert_eq!(server.game.as_str(), "terraria");
        assert_eq!(server.memory_mib.get(), 4096);
        assert_eq!(server.access, Access::LocalNetwork);
    }

    #[test]
    fn a_server_gets_the_defaults() {
        let resolved =
            resolve(vec![user("servers.d/a.d/50-gui.conf", "game = 'terraria'")]).unwrap();
        let server = resolved.config().servers.values().next().unwrap();
        assert_eq!(server.access, Access::ThisComputer);
        assert_eq!(server.port.get(), 7777);
        for key in ["memory_mib", "port", "settings.max_players"] {
            assert_eq!(source(&resolved, &format!("servers.a.{key}")), "default");
        }
    }

    #[test]
    fn a_file_replaces_one_setting_of_the_game() {
        let resolved = resolve(vec![
            user(
                "servers.d/a.d/50-gui.conf",
                "game = 'terraria'\nport = 7000",
            ),
            user("servers.d/a.d/60-b.conf", "\n[settings]\nmax_players = 3"),
        ])
        .unwrap();
        let server = resolved.config().servers.values().next().unwrap();
        assert_eq!(server.port.get(), 7000);
        let id = "max_players".to_owned().try_into().unwrap();
        assert_eq!(server.settings[&id], SettingValue::Number(3));
        assert_eq!(
            source(&resolved, "servers.a.settings.max_players"),
            "User/servers.d/a.d/60-b.conf:3"
        );
        assert_eq!(
            source(&resolved, "servers.a.settings.world_size"),
            "default"
        );
    }

    #[test]
    fn rejects_a_setting_that_the_game_does_not_permit() {
        let messages = errors(vec![
            user(
                "servers.d/a.d/50-gui.conf",
                "game = 'terraria'\n[settings]\nmax_players = 0\nview_distance = 8\nworld_size = 'huge'",
            ),
            user("servers.d/b.d/50-gui.conf", "\ngame = 'tetris'"),
        ]);
        let starts = [
            "User/servers.d/a.d/50-gui.conf:3: `servers.a.settings.max_players`: ",
            "User/servers.d/a.d/50-gui.conf:4: `servers.a.settings.view_distance`: ",
            "User/servers.d/a.d/50-gui.conf:5: `servers.a.settings.world_size`: ",
            "User/servers.d/b.d/50-gui.conf:2: `servers.b.game`: the software does not know the game `tetris`",
        ];
        assert_eq!(messages.len(), starts.len(), "{messages:?}");
        for (message, start) in messages.iter().zip(starts) {
            assert!(message.starts_with(start), "{message}");
        }
    }

    #[test]
    fn reports_each_error_with_the_file_the_line_and_the_key() {
        let messages = errors(vec![
            user(
                "daemon.d/50-a.conf",
                "log_level = 'loud'\n\nstart_with_system = 1\ncolor = 'red'",
            ),
            user(
                "servers.d/a.d/50-b.conf",
                "game = 'terraria'\nmemory_mib = 100",
            ),
        ]);
        let starts = [
            "User/daemon.d/50-a.conf:4: `daemon.color`: unknown field `color`",
            "User/daemon.d/50-a.conf:1: `daemon.log_level`: unknown variant `loud`",
            "User/daemon.d/50-a.conf:3: `daemon.start_with_system`: invalid type: integer `1`",
            "User/servers.d/a.d/50-b.conf:2: `servers.a.memory_mib`: 100 is out of range",
        ];
        assert_eq!(messages.len(), starts.len(), "{messages:?}");
        for (message, start) in messages.iter().zip(starts) {
            assert!(message.starts_with(start), "{message}");
        }
    }

    #[test]
    fn rejects_a_value_that_a_later_file_replaces() {
        let messages = errors(vec![
            file(Layer::Computer, "network.d/10-a.conf", "dns = 'other'"),
            user("network.d/10-a.conf", "dns = 'system'"),
        ]);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with("Computer/network.d/10-a.conf:1: `network.dns`"));
    }

    #[test]
    fn rejects_an_unknown_module_and_an_unknown_feature_also_in_an_empty_file() {
        for (path, name) in [
            ("deamon.d/50-a.conf", "deamon"),
            ("daemon.d/x.d/50-a.conf", "x"),
            ("servers.d/My_World.d/50-a.conf", "My_World"),
            ("servers.d/con.d/50-a.conf", "con"),
        ] {
            let messages = errors(vec![user(path, "")]);
            assert_eq!(messages.len(), 1);
            assert!(
                messages[0].starts_with(&format!("User/{path}: ")),
                "{messages:?}"
            );
            assert!(messages[0].contains(name), "{messages:?}");
        }
    }

    #[test]
    fn rejects_the_name_of_an_empty_table() {
        let messages = errors(vec![user("servers.d/50-a.conf", "\n['Bad Name']")]);
        assert!(messages[0].starts_with("User/servers.d/50-a.conf:2: `servers.Bad Name`"));
    }

    #[test]
    fn rejects_an_incorrect_path() {
        let messages = errors(vec![user("daemon.d/gui.conf", "log_level = 'info'")]);
        assert!(messages[0].starts_with("User/daemon.d/gui.conf: the file name is incorrect"));
    }

    #[test]
    fn reports_the_line_of_a_syntax_error() {
        for (text, line) in [
            ("log_level = 'info'\nlog_level = 'warn'", 2),
            ("\n\nlog_level = ", 3),
            ("log_level = 'info'\r\n[", 2),
        ] {
            let messages = errors(vec![user("daemon.d/50-a.conf", text)]);
            assert!(
                messages[0].starts_with(&format!("User/daemon.d/50-a.conf:{line}: ")),
                "{messages:?}"
            );
        }
    }

    #[test]
    fn rejects_a_server_without_a_game() {
        let messages = errors(vec![
            user("servers.d/a.d/50-gui.conf", "memory_mib = 1024"),
            user("servers.d/60-b.conf", "[b]"),
        ]);
        assert_eq!(
            messages,
            [
                "User/servers.d/a.d/50-gui.conf: `servers.a.game`: this value is necessary, but no file sets it",
                "User/servers.d/60-b.conf: `servers.b.game`: this value is necessary, but no file sets it",
            ]
        );
    }

    #[test]
    fn accepts_the_byte_order_mark_of_windows_editors() {
        let text = "\u{feff}log_level = 'warn'\r\n";
        let resolved = resolve(vec![user("daemon.d/50-a.conf", text)]).unwrap();
        assert_eq!(resolved.config().daemon.log_level, LogLevel::Warn);
    }

    #[test]
    fn writes_the_values_and_their_sources() {
        let resolved =
            resolve(vec![user("servers.d/a.d/50-gui.conf", "game = 'terraria'")]).unwrap();
        assert_eq!(
            resolved.to_toml(true),
            "\
[addons]
selected = [\"cloudflared\"]  # default

[daemon]
log_level = \"info\"  # default
start_with_system = false  # default

[network]
dns = \"quad9\"  # default

[servers.a]
access = \"this-computer\"  # default
game = \"terraria\"  # User/servers.d/a.d/50-gui.conf:1
memory_mib = 2048  # default
port = 7777  # default

[servers.a.settings]
difficulty = \"classic\"  # default
max_players = 8  # default
seed = \"\"  # default
world_size = \"medium\"  # default

[updates]
channel = \"stable\"  # default
"
        );
        assert!(!resolved.to_toml(false).contains('#'));
        let parsed: Table = resolved.to_toml(true).parse().unwrap();
        assert_eq!(parsed, Table::try_from(resolved.config()).unwrap());
    }
}
