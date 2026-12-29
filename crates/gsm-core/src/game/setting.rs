use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{GameDefinition, properties::is_plain_value};
use crate::config::{SettingId, SettingValue};

/// A setting of a game that the user can change, for example the number of players.
///
/// The configuration of each server contains the values. The files of the definition use them
/// with the placeholder `{settings.<id>}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// The identifier in the configuration.
    pub id: SettingId,
    /// The name that the user sees.
    pub name: String,
    /// The game uses the value only when it makes a new world.
    #[serde(default)]
    pub new_world_only: bool,
    /// The permitted values and the default.
    pub value: SettingKind,
}

/// The permitted values of a setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SettingKind {
    /// A number in a range.
    Number {
        /// The smallest permitted number.
        min: u32,
        /// The largest permitted number.
        max: u32,
        /// The default.
        default: u32,
    },
    /// One item of a list.
    Choice {
        /// The items in the order for the user.
        choices: Vec<Choice>,
        /// The `id` of the default.
        default: String,
    },
    /// A short text.
    Text {
        /// The maximum number of characters.
        max_characters: usize,
        /// The default.
        default: String,
    },
}

/// One item of a [`SettingKind::Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The value in the configuration.
    pub id: String,
    /// The value that the game reads.
    pub value: String,
}

impl Setting {
    /// Examines the values in the definition.
    pub(super) fn check(&self) -> Result<(), String> {
        let error = |message| Err(format!("the setting `{}` {message}", self.id));
        if let SettingKind::Choice { choices, .. } = &self.value {
            let ids: BTreeSet<_> = choices.iter().map(|choice| &choice.id).collect();
            if ids.len() != choices.len() {
                return error("has two choices with the same `id`".to_owned());
            }
            if !choices.iter().all(|choice| is_plain_value(&choice.value)) {
                return error("has a value that a game could read incorrectly".to_owned());
            }
        }
        match self.render(&self.default_value()) {
            Ok(_) => Ok(()),
            Err(message) => error(format!("has an incorrect default: {message}")),
        }
    }

    /// The default value.
    #[must_use]
    pub fn default_value(&self) -> SettingValue {
        match &self.value {
            SettingKind::Number { default, .. } => SettingValue::Number(*default),
            SettingKind::Choice { default, .. } | SettingKind::Text { default, .. } => {
                SettingValue::Text(default.clone())
            }
        }
    }

    /// The value in the form that the game reads.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the value is not permitted.
    pub fn render(&self, value: &SettingValue) -> Result<String, String> {
        match (&self.value, value) {
            (SettingKind::Number { min, max, .. }, SettingValue::Number(number)) => {
                if (min..=max).contains(&number) {
                    Ok(number.to_string())
                } else {
                    Err(format!(
                        "{number} is out of range. Use a number from {min} to {max}"
                    ))
                }
            }
            (SettingKind::Number { min, max, .. }, SettingValue::Text(_)) => {
                Err(format!("use a number from {min} to {max}"))
            }
            (SettingKind::Choice { choices, .. }, value) => {
                let mut items = choices.iter();
                let is_selected =
                    |choice: &&Choice| matches!(value, SettingValue::Text(id) if *id == choice.id);
                let found = items.find(is_selected).map(|choice| choice.value.clone());
                found.ok_or_else(|| {
                    let ids: Vec<_> = choices
                        .iter()
                        .map(|choice| format!("`{}`", choice.id))
                        .collect();
                    format!("use one of these values: {}", ids.join(", "))
                })
            }
            (SettingKind::Text { max_characters, .. }, SettingValue::Text(text)) => {
                if !is_plain_value(text) {
                    Err(
                        "use only letters, digits, and symbols of the English keyboard, without `\\`"
                            .to_owned(),
                    )
                } else if text.len() > *max_characters {
                    Err(format!(
                        "the text is too long. Use a maximum of {max_characters} characters"
                    ))
                } else {
                    Ok(text.clone())
                }
            }
            (SettingKind::Text { .. }, SettingValue::Number(_)) => {
                Err("use a text in quotation marks".to_owned())
            }
        }
    }
}

impl GameDefinition {
    /// The setting with this identifier.
    #[must_use]
    pub fn setting(&self, id: &SettingId) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.id == *id)
    }

    /// The value of a setting in the form that the game reads. `None` is the default.
    pub(super) fn render_setting(
        &self,
        id: &SettingId,
        value: Option<&SettingValue>,
    ) -> Result<String, String> {
        let setting = self.setting(id).ok_or_else(|| self.no_setting(id))?;
        setting.render(value.unwrap_or(&setting.default_value()))
    }

    fn no_setting(&self, id: &SettingId) -> String {
        format!("the game {} has no setting `{id}`", self.name)
    }

    /// Examines the values of the user, and adds the defaults of all other settings.
    ///
    /// # Errors
    ///
    /// Returns each incorrect value with a message for the user.
    pub fn complete_settings(
        &self,
        values: BTreeMap<SettingId, SettingValue>,
    ) -> Result<BTreeMap<SettingId, SettingValue>, Vec<(SettingId, String)>> {
        let mut problems = Vec::new();
        for (id, value) in &values {
            let result = match self.setting(id) {
                Some(setting) => setting.render(value).map(drop),
                None => Err(self.no_setting(id)),
            };
            if let Err(message) = result {
                problems.push((id.clone(), message));
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let defaults = self.settings.iter();
        let mut all: BTreeMap<_, _> = defaults
            .map(|setting| (setting.id.clone(), setting.default_value()))
            .collect();
        all.extend(values);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(value: &str) -> Setting {
        toml::from_str(&format!("id = 'a'\nname = 'A'\nvalue = {value}")).unwrap()
    }

    fn number(value: u32) -> SettingValue {
        SettingValue::Number(value)
    }

    fn text(value: &str) -> SettingValue {
        SettingValue::Text(value.to_owned())
    }

    #[test]
    fn a_number_has_a_range() {
        let setting = setting("{ kind = 'number', min = 1, max = 255, default = 8 }");
        assert_eq!(setting.default_value(), number(8));
        assert_eq!(setting.render(&number(1)).unwrap(), "1");
        assert_eq!(setting.render(&number(255)).unwrap(), "255");
        for value in [number(0), number(256), text("8")] {
            let message = setting.render(&value).unwrap_err();
            assert!(message.contains("from 1 to 255"), "{message}");
        }
    }

    #[test]
    fn a_choice_has_a_value_for_the_game() {
        let setting = setting(
            "{ kind = 'choice', default = 'easy', \
             choices = [{ id = 'peaceful', value = '0' }, { id = 'easy', value = '1' }] }",
        );
        assert_eq!(setting.render(&setting.default_value()).unwrap(), "1");
        assert_eq!(setting.render(&text("peaceful")).unwrap(), "0");
        // The value for the game is not a value for the user.
        for value in [text("0"), text("Easy"), text(""), number(1)] {
            let message = setting.render(&value).unwrap_err();
            assert!(message.contains("`peaceful`, `easy`"), "{message}");
        }
    }

    #[test]
    fn a_text_is_short_and_plain() {
        let setting = setting("{ kind = 'text', max_characters = 10, default = '' }");
        assert_eq!(setting.render(&setting.default_value()).unwrap(), "");
        assert_eq!(setting.render(&text("a = b #{c}")).unwrap(), "a = b #{c}");
        for value in [
            text("12345678901"),
            text("a\nb"),
            text("a\\nb"),
            text("é"),
            number(1),
        ] {
            assert!(setting.render(&value).is_err(), "{value:?}");
        }
    }
}
