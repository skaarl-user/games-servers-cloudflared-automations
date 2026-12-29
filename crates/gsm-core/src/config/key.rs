use std::fmt;

use toml::{Table, Value};

/// The full name of one value, for example `daemon.log_level`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(Vec<String>);

impl Key {
    pub(crate) fn new(segments: Vec<String>) -> Self {
        Self(segments)
    }

    /// The parts of the name.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.0
    }

    /// The name of the table that contains this value, and the name of the value in this table.
    pub(crate) fn split_last(&self) -> (&[String], &str) {
        match self.0.split_last() {
            Some((last, table)) => (table, last),
            None => (&[], ""),
        }
    }

    pub(crate) fn child(&self, segment: &str) -> Self {
        Self(self.0.iter().cloned().chain([segment.to_owned()]).collect())
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.join("."))
    }
}

/// Adds one value to a table, and makes the tables that contain it.
pub(crate) fn insert(table: &mut Table, key: &[String], value: Value) {
    match key {
        [] => {}
        [last] => {
            table.insert(last.clone(), value);
        }
        [first, rest @ ..] => {
            let entry = table
                .entry(first.clone())
                .or_insert_with(|| Value::Table(Table::new()));
            if let Value::Table(inner) = entry {
                insert(inner, rest, value);
            }
        }
    }
}

/// Lists all values that are not tables, with their full names.
pub(crate) fn leaves(table: Table, parent: &Key) -> Vec<(Key, Value)> {
    table
        .into_iter()
        .flat_map(|(name, value)| {
            let key = parent.child(&name);
            match value {
                Value::Table(inner) => leaves(inner, &key),
                value => vec![(key, value)],
            }
        })
        .collect()
}
