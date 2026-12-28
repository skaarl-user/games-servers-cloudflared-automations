use std::{error::Error, fmt};

use super::Key;

/// One error in the configuration, with its location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// The file that caused the error.
    pub file: Option<String>,
    /// The line in the file. The first line is 1.
    pub line: Option<usize>,
    /// The value that caused the error. A syntax error or an incorrect path has no key.
    pub key: Option<Key>,
    /// The cause.
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(formatter, "{file}:")?;
            if let Some(line) = self.line {
                write!(formatter, "{line}:")?;
            }
            formatter.write_str(" ")?;
        }
        if let Some(key) = &self.key {
            write!(formatter, "`{key}`: ")?;
        }
        formatter.write_str(&self.message)
    }
}

impl Error for ConfigError {}
