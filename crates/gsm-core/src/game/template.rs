use serde::Deserialize;

use crate::config::SettingId;

/// A text with placeholders, for example `-Xmx{memory_mib}M`.
///
/// The list of placeholders is fixed. There are no expressions, and there is no other use of braces.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Template(Vec<Part>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Placeholder(Placeholder),
}

/// A value that the software writes into a [`Template`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placeholder {
    /// `{memory_mib}`: the memory setting of the server.
    MemoryMib,
    /// `{password}`: the password of the server. It is permitted only in a file.
    Password,
    /// `{ports.<id>}`: the port of the server in the isolation.
    Port(String),
    /// `{settings.<id>}`: a setting of the server. It is permitted only in a file.
    Setting(SettingId),
}

impl Placeholder {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "memory_mib" => Ok(Self::MemoryMib),
            "password" => Ok(Self::Password),
            _ => match name.split_once('.') {
                Some(("ports", id)) => Ok(Self::Port(id.to_owned())),
                Some(("settings", id)) => id.to_owned().try_into().map(Self::Setting),
                _ => Err(format!(
                    "`{{{name}}}` is not a placeholder. Use `{{memory_mib}}`, `{{password}}`, \
                     `{{ports.<id>}}`, or `{{settings.<id>}}`"
                )),
            },
        }
    }
}

impl Template {
    /// The placeholders in the text.
    pub fn placeholders(&self) -> impl Iterator<Item = &Placeholder> {
        self.0.iter().filter_map(|part| match part {
            Part::Text(_) => None,
            Part::Placeholder(placeholder) => Some(placeholder),
        })
    }

    /// Replaces each placeholder. A value with braces does not become a new placeholder.
    pub(super) fn render<E>(
        &self,
        value: impl Fn(&Placeholder) -> Result<String, E>,
    ) -> Result<String, E> {
        self.0
            .iter()
            .map(|part| match part {
                Part::Text(text) => Ok(text.clone()),
                Part::Placeholder(placeholder) => value(placeholder),
            })
            .collect()
    }
}

impl TryFrom<String> for Template {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let mut parts = Vec::new();
        let mut rest = text.as_str();
        while let Some(start) = rest.find(['{', '}']) {
            let (before, braces) = rest.split_at(start);
            let (name, after) = braces
                .strip_prefix('{')
                .and_then(|inner| inner.split_once('}'))
                .ok_or_else(|| format!("`{text}` contains a brace without its pair"))?;
            parts.push(Part::Text(before.to_owned()));
            parts.push(Part::Placeholder(Placeholder::parse(name)?));
            rest = after;
        }
        parts.push(Part::Text(rest.to_owned()));
        Ok(Self(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(text: &str) -> Result<String, String> {
        Template::try_from(text.to_owned())?.render(|placeholder| {
            Ok(match placeholder {
                Placeholder::MemoryMib => "2048".to_owned(),
                Placeholder::Password => "{memory_mib}".to_owned(),
                Placeholder::Port(id) => format!("<{id}>"),
                Placeholder::Setting(id) => format!("[{id}]"),
            })
        })
    }

    #[test]
    fn replaces_each_placeholder_one_time() {
        assert_eq!(render("").unwrap(), "");
        assert_eq!(render("--nogui").unwrap(), "--nogui");
        assert_eq!(render("-Xmx{memory_mib}M").unwrap(), "-Xmx2048M");
        assert_eq!(render("{ports.game}{ports.web}").unwrap(), "<game><web>");
        assert_eq!(render("{settings.seed}").unwrap(), "[seed]");
        assert_eq!(render("a{password}b").unwrap(), "a{memory_mib}b");
    }

    #[test]
    fn rejects_an_unknown_placeholder_and_a_single_brace() {
        for text in [
            "{",
            "}",
            "a}b",
            "{memory_mib",
            "{}",
            "{java}",
            "{MEMORY_MIB}",
            "{ memory_mib }",
            "{{memory_mib}}",
            "{memory_mib}}",
            "$(id) {env.HOME}",
            "{settings.}",
            "{settings.A b}",
        ] {
            assert!(render(text).is_err(), "{text}");
        }
    }
}
