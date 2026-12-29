//! The text format of the files of Steam.
//!
//! ```text
//! "AppState"
//! {
//!     "appid"        "105600"
//!     "UserConfig"
//!     {
//!         "BetaKey"  "public"
//!     }
//! }
//! ```

use std::{iter::Peekable, str::Chars};

/// The files of Steam have fewer levels than this. The limit protects the stack.
const MAX_DEPTH: usize = 16;

/// A list of names with their values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group(Vec<(String, Value)>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Text(String),
    Group(Group),
}

impl Group {
    /// Reads a file that contains one group. The name of this group has no importance.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut characters = text.chars().peekable();
        let Self(mut entries) = group(&mut characters, MAX_DEPTH)?;
        match (entries.pop(), entries.is_empty(), characters.next()) {
            (Some((_, Value::Group(group))), true, None) => Some(group),
            _ => None,
        }
    }

    /// The text with this name. Steam ignores the difference between capital and small letters.
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        let Self(entries) = self;
        entries.iter().find_map(|(other, value)| match value {
            Value::Text(text) if other.eq_ignore_ascii_case(name) => Some(text.as_str()),
            _ => None,
        })
    }

    /// The groups in this group.
    pub(crate) fn groups(&self) -> impl Iterator<Item = &Self> {
        let Self(entries) = self;
        entries.iter().filter_map(|(_, value)| match value {
            Value::Group(group) => Some(group),
            Value::Text(_) => None,
        })
    }
}

/// Reads the entries until `}` or the end of the text. The caller reads `}`.
fn group(characters: &mut Peekable<Chars>, depth: usize) -> Option<Group> {
    let depth = depth.checked_sub(1)?;
    let mut entries = Vec::new();
    loop {
        if matches!(next(characters), None | Some('}')) {
            return Some(Group(entries));
        }
        let name = text(characters)?;
        let value = if next(characters)? == '{' {
            characters.next();
            let group = group(characters, depth)?;
            characters.next_if_eq(&'}')?;
            Value::Group(group)
        } else {
            Value::Text(text(characters)?)
        };
        entries.push((name, value));
    }
}

/// The next character that is not a space. It stays in the text.
fn next(characters: &mut Peekable<Chars>) -> Option<char> {
    while characters
        .next_if(|character| character.is_whitespace())
        .is_some()
    {}
    characters.peek().copied()
}

fn text(characters: &mut Peekable<Chars>) -> Option<String> {
    characters.next_if_eq(&'"')?;
    let mut text = String::new();
    loop {
        text.push(match characters.next()? {
            '"' => return Some(text),
            '\\' => match characters.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            },
            other => other,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_file_of_steam() {
        let text = "\"libraryfolders\"\r\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\
                    \t\t\"label\"\t\t\"\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"105600\"\t\t\"1\"\n\t\t}\n\t}\n\
                    \t\"1\"\n\t{\n\t\t\"Path\"\t\t\"D:\\\\Jogos {a} \\\"b\\\" é\"\n\t}\n\t\"a\" \"b\"\n}\n";
        let file = Group::parse(text).unwrap();
        let paths: Vec<_> = file.groups().map(|group| group.text("path")).collect();
        assert_eq!(
            paths,
            [
                Some(r"C:\Program Files (x86)\Steam"),
                Some("D:\\Jogos {a} \"b\" é")
            ]
        );
        assert_eq!(file.text("a"), Some("b"));
        // A group is not a text.
        assert_eq!(file.text("0"), None);
    }

    #[test]
    fn an_incorrect_file_is_not_a_group() {
        for text in [
            "",
            "\"a\"",
            "\"a\" \"b\"",
            "\"a\" {",
            "\"a\" { \"b\" }",
            "\"a\" { \"b\" \"c }",
            "\"a\" { \"b\" \"c\\",
            "\"a\" { } }",
            "\"a\" { } \"b\" { }",
            "{ }",
            "a { }",
            "\0\0\0",
            &"\"a\" { ".repeat(100_000),
        ] {
            assert_eq!(Group::parse(text), None, "{text:.40}");
        }
    }
}
