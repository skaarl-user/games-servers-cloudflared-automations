use std::fmt;

use serde::{Deserialize, Serialize};

/// A path in the directory of a game server, with the separator `/`.
///
/// It cannot leave this directory: it is not absolute, and it has no segment `..`.
/// It does not protect against a link in the directory. The program that opens the file must do this.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelativePath(String);

impl RelativePath {
    /// The path as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The names of the directories and of the file.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }
}

impl TryFrom<String> for RelativePath {
    type Error = String;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        if path.split('/').all(is_segment) {
            Ok(Self(path))
        } else {
            Err(format!(
                "`{path}` is not a permitted path. Use a path in the directory of the server, \
                 with letters, digits, `.`, `_`, `-`, and the separator `/`"
            ))
        }
    }
}

impl From<RelativePath> for String {
    fn from(path: RelativePath) -> Self {
        path.0
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Windows ignores a dot at the end of a name. Thus, such a name is not permitted.
/// This rule also refuses `.` and `..`.
fn is_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.ends_with('.')
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_cannot_leave_the_directory() {
        for path in ["server.jar", "world", "worlds/world.wld", "a/.b/c-d_e.1"] {
            let parsed = RelativePath::try_from(path.to_owned()).unwrap();
            assert_eq!(parsed.segments().collect::<Vec<_>>().join("/"), path);
        }
        for path in [
            "",
            "/etc/passwd",
            "..",
            "../world",
            "world/../..",
            "world/./a",
            "world//a",
            "world/",
            "C:/Windows",
            "C:",
            "world\\..\\..",
            "\\\\server\\share",
            "world:stream",
            "world.",
            "a b",
            "a\0b",
            "a\nb",
        ] {
            assert!(RelativePath::try_from(path.to_owned()).is_err(), "{path:?}");
        }
    }
}
