//! Texts that need care: secrets, console commands, and the output of a game server.
//!
//! A stranger can control the output of a game server (`docs/security/threat-model.md`).
//! These types make sure that no other module must remember the rules for such a text.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

/// A text that must not be in a log, in a configuration file, or on a command line.
///
/// It has no `Display`, and its `Debug` output hides the value. It also has no `Serialize`.
/// Thus, a message that contains a secret must say so. See [`Secret::serialize_exposed`].
///
/// ```
/// use gsm_core::text::Secret;
///
/// let password = Secret::new("correct horse");
/// assert_eq!(format!("{password:?}"), "Secret(hidden)");
/// assert_eq!(password.expose(), "correct horse");
/// ```
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Hides a text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// Shows the text. Use it only at the location that needs the value.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Writes the value into a message: `#[serde(serialize_with = "Secret::serialize_exposed")]`.
    ///
    /// # Errors
    ///
    /// Returns the error of the serializer.
    pub fn serialize_exposed<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(hidden)")
    }
}

/// One command for the console of a game server.
///
/// It is one line without control characters. Thus, one command cannot contain a second command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConsoleLine(String);

impl ConsoleLine {
    const MAX_BYTES: usize = 4096;

    /// The command as text, without a line end.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ConsoleLine {
    type Error = String;

    fn try_from(line: String) -> Result<Self, Self::Error> {
        if line.trim().is_empty() {
            Err("the console command is empty".to_owned())
        } else if line.len() > Self::MAX_BYTES {
            let max = Self::MAX_BYTES;
            Err(format!("the console command is longer than {max} bytes"))
        } else if line.chars().any(is_unsafe) {
            Err("the console command contains a line end or a control character".to_owned())
        } else {
            Ok(Self(line))
        }
    }
}

impl FromStr for ConsoleLine {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        line.to_owned().try_into()
    }
}

impl From<ConsoleLine> for String {
    fn from(line: ConsoleLine) -> Self {
        line.0
    }
}

/// One line of the output of a game server, safe to show as text.
///
/// The conversion removes control characters and the characters that change the text direction.
/// It also limits the length. The conversion cannot fail, because the user must see each line.
///
/// ```
/// use gsm_core::text::LogLine;
///
/// let line = LogLine::from("\u{1b}]0;title\u{7}Player joined\r".to_owned());
/// assert_eq!(line.as_str(), "]0;titlePlayer joined");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct LogLine(String);

impl LogLine {
    /// The maximum number of characters. The conversion removes the other characters.
    pub const MAX_CHARS: usize = 1024;

    /// Makes a line from the bytes of a game server. Bytes that are not UTF-8 become `�`.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        // The limit applies before the conversion. A line without an end must not use much memory.
        let end = bytes.len().min(Self::MAX_CHARS * 4);
        String::from_utf8_lossy(&bytes[..end]).into_owned().into()
    }

    /// The line as text, without a line end.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for LogLine {
    fn from(text: String) -> Self {
        Self(
            text.chars()
                .map(|character| if character == '\t' { ' ' } else { character })
                .filter(|character| !is_unsafe(*character))
                .take(Self::MAX_CHARS)
                .collect(),
        )
    }
}

impl From<LogLine> for String {
    fn from(line: LogLine) -> Self {
        line.0
    }
}

/// Tells if a character can change the terminal, the line, or the order of the other characters.
fn is_unsafe(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            // Line and paragraph separators.
            '\u{2028}' | '\u{2029}'
            // The byte order mark. The Terraria server writes it into its output.
            | '\u{feff}'
            // Characters that change the text direction. They can hide the real text.
            | '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_hidden_in_each_debug_output() {
        #[derive(Debug)]
        struct Outer {
            _password: Option<Secret>,
        }
        let outer = Outer {
            _password: Some(Secret::new("swordfish")),
        };
        assert!(!format!("{outer:?}{outer:#?}").contains("swordfish"));
    }

    #[test]
    fn a_console_command_is_one_line() {
        assert_eq!(
            "say hello".parse::<ConsoleLine>().unwrap().as_str(),
            "say hello"
        );
        for line in [
            "",
            "  ",
            "say a\nstop",
            "say a\rstop",
            "say a\0",
            "say \u{1b}[31m",
            "say a\u{2028}stop",
        ] {
            assert!(line.parse::<ConsoleLine>().is_err(), "{line:?}");
        }
        assert!("a".repeat(4096).parse::<ConsoleLine>().is_ok());
        assert!("a".repeat(4097).parse::<ConsoleLine>().is_err());
    }

    #[test]
    fn a_log_line_has_no_harmful_characters() {
        for (hostile, safe) in [
            ("a\u{1b}[2Jb", "a[2Jb"),
            ("a\r\nb", "ab"),
            ("a\tb", "a b"),
            ("a\u{9b}31mb", "a31mb"),
            ("user\u{202e}gpj.exe", "usergpj.exe"),
            ("a\u{2067}b\u{2069}", "ab"),
            ("\u{feff}Error", "Error"),
            ("Ünïcode ✓ 你好", "Ünïcode ✓ 你好"),
        ] {
            assert_eq!(
                LogLine::from(hostile.to_owned()).as_str(),
                safe,
                "{hostile:?}"
            );
        }
    }

    #[test]
    fn a_log_line_has_a_limited_length() {
        let line = LogLine::from_bytes("é".repeat(100_000).as_bytes());
        assert_eq!(line.as_str().chars().count(), LogLine::MAX_CHARS);
        let line = LogLine::from("a".repeat(LogLine::MAX_CHARS + 1));
        assert_eq!(line.as_str().len(), LogLine::MAX_CHARS);
    }

    #[test]
    fn a_log_line_accepts_bytes_that_are_not_text() {
        assert_eq!(LogLine::from_bytes(b"a\xffb").as_str(), "a\u{fffd}b");
        assert_eq!(LogLine::from_bytes(b"").as_str(), "");
    }
}
