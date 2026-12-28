use std::fmt;

use serde::Deserialize;

/// The name of a value in a `properties` file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct PropertyName(String);

impl TryFrom<String> for PropertyName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        let is_permitted =
            |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
        if !name.is_empty() && name.bytes().all(is_permitted) {
            Ok(Self(name))
        } else {
            Err(format!("`{name}` is not a permitted name of a property"))
        }
    }
}

impl fmt::Display for PropertyName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Tells if all games read this value in the same way.
///
/// Java reads `\` as the start of an escape sequence, and Terraria does not. A line end starts a new value.
/// Java also removes spaces at the start. The two programs do not use the same encoding in all versions.
pub(super) fn is_plain_value(value: &str) -> bool {
    value.trim() == value
        && value
            .bytes()
            .all(|byte| (byte.is_ascii_graphic() || byte == b' ') && byte != b'\\')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_no_separator() {
        for name in ["server-port", "query.port", "worldname", "a_b"] {
            assert!(PropertyName::try_from(name.to_owned()).is_ok(), "{name}");
        }
        for name in ["", "a=b", "a:b", "a b", "#a", "!a", "a\nb", "a\\", "é"] {
            assert!(PropertyName::try_from(name.to_owned()).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_value_is_one_plain_line() {
        for value in [
            "",
            "true",
            "127.0.0.1",
            "worlds/world.wld",
            "a = b #c!",
            "p{ss}:w",
        ] {
            assert!(is_plain_value(value), "{value:?}");
        }
        for value in [
            "a\nupnp=1",
            "a\rb",
            "a\\",
            "a\\u000ab",
            " a",
            "a ",
            "a\tb",
            "a\0",
            "é",
        ] {
            assert!(!is_plain_value(value), "{value:?}");
        }
    }
}
