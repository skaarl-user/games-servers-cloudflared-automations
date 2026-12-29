//! The commands for the configuration.

use gsm_core::{
    config::ServerName,
    game::SettingKind,
    message::{Command, ConfigEntry, Reply},
};
use toml::Value;

use crate::{
    arguments::Config,
    daemon::{Daemon, UNEXPECTED},
    terminal::{Failure, show, table},
    wait,
};

pub(crate) async fn run(daemon: &mut Daemon, command: Config) -> Result<(), Failure> {
    let key = match command {
        Config::Show { sources } => {
            let text = ConfigEntry::to_toml(&entries(daemon).await?, sources);
            return show(text.trim_end());
        }
        Config::Set { key, value } => {
            // If the present configuration is not correct, this command possibly corrects it.
            let entries = entries(daemon).await.unwrap_or_default();
            let present = entries.into_iter().find(|entry| entry.key == key);
            let value = parse(&value, present.map(|entry| entry.value).as_ref());
            daemon
                .order(Command::SetConfigValue {
                    key: key.clone(),
                    value,
                })
                .await?;
            key
        }
        Config::Reset { key } => {
            let command = Command::ResetConfigValue { key: key.clone() };
            daemon.order(command).await?;
            key
        }
    };
    let entry = entries(daemon)
        .await?
        .into_iter()
        .find(|entry| entry.key == key);
    if let Some(entry) = entry {
        show(format!("{key} = {}  # {}", entry.value, entry.source))?;
    }
    if key.starts_with("servers.") {
        show("A server that operates uses this value after its next start.")?;
    }
    Ok(())
}

async fn entries(daemon: &mut Daemon) -> Result<Vec<ConfigEntry>, Failure> {
    match daemon.request(Command::ShowConfig).await? {
        Reply::Config(entries) => Ok(entries),
        _ => Err(UNEXPECTED.into()),
    }
}

/// Reads a value that the user typed. The type of the present value removes the doubt about a text such as `123`.
fn parse(text: &str, present: Option<&Value>) -> Value {
    if matches!(present, Some(Value::String(_))) {
        return text.into();
    }
    // The value is a part of a file, because the TOML format has no single values.
    let parsed = format!("value = {text}").parse::<toml::Table>();
    let value = parsed.ok().filter(|table| table.len() == 1);
    let value = value.and_then(|mut table| table.remove("value"));
    value.unwrap_or_else(|| text.into())
}

/// Shows the settings of a server and their permitted values.
pub(crate) async fn settings(daemon: &mut Daemon, server: ServerName) -> Result<(), Failure> {
    let summary = wait::require(daemon, &server).await?;
    let Reply::Games(games) = daemon.request(Command::ListGames).await? else {
        return Err(UNEXPECTED.into());
    };
    let game = games.into_iter().find(|game| game.id == summary.game);
    let settings = game.map_or_default(|game| game.settings);
    let prefix = format!("servers.{}.", server.as_str());
    let mut rows = vec![["NAME", "VALUE", "PERMITTED VALUES", "DESCRIPTION"].map(str::to_owned)];
    for entry in entries(daemon).await? {
        let Some(name) = entry.key.strip_prefix(&prefix) else {
            continue;
        };
        let setting = name.strip_prefix("settings.").and_then(|id| {
            let mut settings = settings.iter();
            settings.find(|setting| setting.id.as_str() == id)
        });
        let (permitted, description) = match (name, setting) {
            (_, Some(setting)) => {
                let note = if setting.new_world_only {
                    " (only for a new world)"
                } else {
                    ""
                };
                (permitted(&setting.value), format!("{}{note}", setting.name))
            }
            ("access", _) => (
                "this-computer, local-network".to_owned(),
                "Computers that can connect directly".to_owned(),
            ),
            ("port", _) => (
                "1024 to 65535".to_owned(),
                "Port for the players".to_owned(),
            ),
            ("memory_mib", _) => ("in MiB".to_owned(), "Memory for the server".to_owned()),
            // The game of a server cannot change after the installation.
            _ => continue,
        };
        rows.push([
            entry.key.clone(),
            entry.value.to_string(),
            permitted,
            description,
        ]);
    }
    show(table(&rows))?;
    show(format!(
        "\nTo change a value, use `gsm config set {prefix}memory_mib 4096`\n\
         A server that operates uses the new value after its next start."
    ))
}

fn permitted(kind: &SettingKind) -> String {
    match kind {
        SettingKind::Number { min, max, .. } => format!("{min} to {max}"),
        SettingKind::Choice { choices, .. } => {
            let ids: Vec<_> = choices.iter().map(|choice| choice.id.as_str()).collect();
            ids.join(", ")
        }
        SettingKind::Text { max_characters, .. } => {
            format!("a text with a maximum of {max_characters} characters")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_has_the_type_of_the_present_value() {
        let text = Value::from("easy");
        let number = Value::from(20);
        assert_eq!(parse("12345", Some(&text)), "12345".into());
        assert_eq!(parse("\"a\"", Some(&text)), "\"a\"".into());
        assert_eq!(parse("30", Some(&number)), 30.into());
        assert_eq!(parse("many", Some(&number)), "many".into());
        assert_eq!(parse("true", None), true.into());
        assert_eq!(parse("quad9", None), "quad9".into());
        assert_eq!(parse("['cloudflared']", None), vec!["cloudflared"].into());
        // This text is not one value.
        assert_eq!(parse("1\nother = 2", None), "1\nother = 2".into());
    }
}
