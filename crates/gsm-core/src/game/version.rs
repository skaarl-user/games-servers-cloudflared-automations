use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

/// The version of a game: numbers with dots, for example `1.21.11`.
///
/// The comparison uses the numbers. Thus, `1.21.9` is older than `1.21.11`, and `1.21.11` is older than `26.1`.
///
/// ```
/// use gsm_core::game::Version;
///
/// let version = |text: &str| text.parse::<Version>().unwrap();
/// assert!(version("1.21.9") < version("1.21.11"));
/// assert!(version("1.21") < version("1.21.1"));
/// assert!("26.5-pre-1".parse::<Version>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(Vec<u32>);

impl FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.split('.')
            .map(number)
            .collect::<Option<_>>()
            .map(Self)
            .ok_or_else(|| {
                format!("`{text}` is not a version. Use numbers with dots, for example `1.21.11`")
            })
    }
}

/// `parse` alone also permits `+1` and `01`. Then two texts could be the same version.
fn number(text: &str) -> Option<u32> {
    text.parse()
        .ok()
        .filter(|number: &u32| number.to_string() == text)
}

/// ```
/// use gsm_core::game::Version;
///
/// assert_eq!(Version::from([1, 21, 11]).to_string(), "1.21.11");
/// ```
impl<const N: usize> From<[u32; N]> for Version {
    fn from(numbers: [u32; N]) -> Self {
        Self(numbers.into())
    }
}

impl TryFrom<String> for Version {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let numbers: Vec<_> = self.0.iter().map(ToString::to_string).collect();
        formatter.write_str(&numbers.join("."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_is_the_order_of_the_numbers() {
        let texts = [
            "1.4.4.9", "1.4.6.2", "1.18", "1.18.1", "1.18.2", "1.21.9", "1.21.11", "26.1", "26.1.2",
        ];
        let versions: Vec<Version> = texts.iter().map(|text| text.parse().unwrap()).collect();
        assert!(versions.is_sorted_by(|a, b| a < b));
        for (version, text) in versions.iter().zip(texts) {
            assert_eq!(version.to_string(), text);
        }
    }

    #[test]
    fn a_different_text_is_not_a_version() {
        for text in [
            "",
            ".",
            "1.",
            ".1",
            "1..2",
            "1.18.2-pre1",
            "22w13oneblockatatime",
            "1.+2",
            "1.02",
            "-1",
            " 1.2",
            "1.2\n",
            "4294967296",
            "1.٢",
        ] {
            assert!(text.parse::<Version>().is_err(), "{text:?}");
        }
    }
}
