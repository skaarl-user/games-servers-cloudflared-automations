use toml::{Table, Value};

use super::{ServerName, key::insert};

/// The name of the file that the daemon writes for its clients (ADR 0008).
const FILE: &str = "50-gui.conf";
const HEADER: &str = "\
# The software writes this file. It replaces the full file when you change a setting.
# To add your own values, make a different file in this directory, for example `60-local.conf`.
";
/// The modules that have no features.
const MODULES: [&str; 4] = ["addons", "daemon", "network", "updates"];

/// The location of one value in the files that the daemon writes for its clients.
///
/// The software never changes a file of the user or of the installer.
///
/// ```
/// use gsm_core::config::ClientValue;
///
/// let value = ClientValue::find("servers.survival.memory_mib").unwrap();
/// assert_eq!(value.relative_path(), "servers.d/survival.d/50-gui.conf");
/// let text = value.set("game = 'terraria'", &4096.into()).unwrap();
/// assert!(text.ends_with("game = \"terraria\"\nmemory_mib = 4096\n"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientValue {
    relative_path: String,
    /// The name of the value in this file.
    key: Vec<String>,
}

impl ClientValue {
    /// Finds the location of a value from its full name, for example `daemon.log_level`.
    ///
    /// The name can be the name of a value that does not exist. [`resolve`](super::resolve()) examines this.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if there is no file for this name.
    pub fn find(key: &str) -> Result<Self, String> {
        let unknown = || {
            format!(
                "there is no setting with the name `{key}`. \
                 Use a name from the list of all settings, for example `daemon.log_level`"
            )
        };
        let parts: Vec<_> = key.split('.').map(str::to_owned).collect();
        if parts.iter().any(String::is_empty) {
            return Err(unknown());
        }
        let (relative_path, key) = match parts.as_slice() {
            [module, key @ ..] if MODULES.contains(&module.as_str()) => {
                (format!("{module}.d/{FILE}"), key)
            }
            [module, server, key @ ..] if module == "servers" => {
                // The name of the server becomes the name of a directory.
                let server = ServerName::try_from(server.clone())?;
                (Self::server_file(&server), key)
            }
            _ => return Err(unknown()),
        };
        if key.is_empty() {
            return Err(unknown());
        }
        Ok(Self {
            relative_path,
            key: key.to_owned(),
        })
    }

    /// The file with the settings of one server. The path is in the directory of the user, with the separator `/`.
    #[must_use]
    pub fn server_file(server: &ServerName) -> String {
        format!("servers.d/{}.d/{FILE}", server.as_str())
    }

    /// The path in the directory of the user, with the separator `/`.
    #[must_use]
    pub fn relative_path(&self) -> &str {
        &self.relative_path
    }

    /// Makes the new contents of the file with a different value. `text` is the present contents.
    ///
    /// The caller must examine the full configuration with the new contents before it writes the file.
    ///
    /// # Errors
    ///
    /// Returns a message if the present contents are not correct.
    pub fn set(&self, text: &str, value: &Value) -> Result<String, String> {
        let mut table = parse(text)?;
        insert(&mut table, &self.key, value.clone());
        if get(&table, &self.key) == Some(value) {
            write(&table)
        } else {
            // One of the tables is a value in the present contents.
            Err(format!("`{}` is not a setting", self.key.join(".")))
        }
    }

    /// Makes the new contents of the file without the value. The software then uses the value of an earlier layer.
    ///
    /// # Errors
    ///
    /// Returns a message if the present contents are not correct.
    pub fn reset(&self, text: &str) -> Result<String, String> {
        let mut table = parse(text)?;
        remove(&mut table, &self.key);
        write(&table)
    }
}

fn parse(text: &str) -> Result<Table, String> {
    text.parse()
        .map_err(|error: toml::de::Error| error.message().to_owned())
}

fn write(table: &Table) -> Result<String, String> {
    toml::to_string(table)
        .map(|values| format!("{HEADER}{values}"))
        .map_err(|error| error.to_string())
}

fn get<'a>(table: &'a Table, key: &[String]) -> Option<&'a Value> {
    let (last, tables) = key.split_last()?;
    tables
        .iter()
        .try_fold(table, |table, name| table.get(name)?.as_table())?
        .get(last)
}

fn remove(table: &mut Table, key: &[String]) {
    match key {
        [] => {}
        [last] => {
            table.remove(last);
        }
        [first, rest @ ..] => {
            if let Some(Value::Table(inner)) = table.get_mut(first) {
                remove(inner, rest);
                if inner.is_empty() {
                    table.remove(first);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changes a value, and gives the contents without the comment of the software.
    fn set(text: &str, key: &str, value: impl Into<Value>) -> String {
        let text = ClientValue::find(key).unwrap().set(text, &value.into());
        text.unwrap().strip_prefix(HEADER).unwrap().to_owned()
    }

    #[test]
    fn finds_the_file_of_each_module() {
        for (key, path) in [
            ("daemon.log_level", "daemon.d/50-gui.conf"),
            ("addons.selected", "addons.d/50-gui.conf"),
            ("servers.a.game", "servers.d/a.d/50-gui.conf"),
            (
                "servers.a.settings.max_players",
                "servers.d/a.d/50-gui.conf",
            ),
        ] {
            let value = ClientValue::find(key).unwrap();
            assert_eq!(value.relative_path(), path);
            // The software must be able to read each file that it writes.
            assert!(crate::config::place::Place::parse(path).is_ok());
        }
    }

    #[test]
    fn a_name_cannot_leave_the_configuration_directory() {
        for key in [
            "",
            "daemon",
            "servers",
            "servers.a",
            "other.a",
            "servers.../../a.b",
            "servers.../..",
            "servers.a/b.game",
            "servers.C:.game",
            "servers.con.game",
            "daemon.",
            ".log_level",
            "daemon..log_level",
        ] {
            assert!(ClientValue::find(key).is_err(), "{key}");
        }
    }

    #[test]
    fn changes_only_one_value() {
        let text = set("", "servers.a.game", "terraria");
        assert_eq!(text, "game = \"terraria\"\n");
        let text = set(&text, "servers.a.settings.max_players", 4);
        let text = set(&text, "servers.a.settings.world_size", "small");
        let text = set(&text, "servers.a.settings.max_players", 5);
        assert_eq!(
            text,
            "game = \"terraria\"\n\n[settings]\nmax_players = 5\nworld_size = \"small\"\n"
        );
        let reset = |text: &str, key| {
            let text = ClientValue::find(key).unwrap().reset(text).unwrap();
            text.strip_prefix(HEADER).unwrap().to_owned()
        };
        let text = reset(&text, "servers.a.settings.max_players");
        assert_eq!(
            text,
            "game = \"terraria\"\n\n[settings]\nworld_size = \"small\"\n"
        );
        let text = reset(&text, "servers.a.settings.world_size");
        assert_eq!(text, "game = \"terraria\"\n");
        assert_eq!(reset(&text, "servers.a.port"), text);
        assert_eq!(reset(&text, "servers.a.settings.max_players"), text);
    }

    #[test]
    fn a_text_cannot_add_a_value() {
        let text = set("", "servers.a.game", "a\"\nmemory_mib = 1 #");
        let table: Table = text.parse().unwrap();
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn does_not_replace_a_file_that_is_not_correct() {
        let value = ClientValue::find("daemon.log_level").unwrap();
        assert!(value.set("log_level = ", &"info".into()).is_err());
        assert!(value.reset("[").is_err());
        let value = ClientValue::find("servers.a.game.name").unwrap();
        assert!(value.set("game = 'terraria'", &"a".into()).is_err());
    }
}
