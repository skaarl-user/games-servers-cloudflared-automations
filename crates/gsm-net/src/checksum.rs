use std::fmt;

use aws_lc_rs::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY, SHA256};

/// The checksum that a publisher supplies for its data.
///
/// The `Display` output is the name of the algorithm and the lowercase hexadecimal value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checksum {
    /// A SHA-256 hash. Use it when the publisher supplies it.
    Sha256([u8; 32]),
    /// A SHA-1 hash. Use it only when the publisher supplies no other hash (ADR 0006).
    Sha1([u8; 20]),
}

impl Checksum {
    /// Reads a SHA-256 hash of 64 hexadecimal digits.
    ///
    /// # Errors
    ///
    /// The text is not a SHA-256 hash.
    pub fn sha256(hex: &str) -> Result<Self, InvalidChecksum> {
        from_hex(hex).map(Self::Sha256)
    }

    /// Reads a SHA-1 hash of 40 hexadecimal digits.
    ///
    /// # Errors
    ///
    /// The text is not a SHA-1 hash.
    pub fn sha1(hex: &str) -> Result<Self, InvalidChecksum> {
        from_hex(hex).map(Self::Sha1)
    }

    /// Compares the hash of the data with this checksum.
    ///
    /// # Errors
    ///
    /// The data is not the data of the publisher. Do not use it.
    pub fn verify(&self, data: &[u8]) -> Result<(), ChecksumMismatch> {
        let mut verifier = Verifier::new(*self);
        verifier.update(data);
        verifier.finish()
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Sha256(hash) => hash,
            Self::Sha1(hash) => hash,
        }
    }
}

impl fmt::Display for Checksum {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let algorithm = match self {
            Self::Sha256(_) => "SHA-256",
            Self::Sha1(_) => "SHA-1",
        };
        write!(formatter, "{algorithm} {}", to_hex(self.bytes()))
    }
}

/// Data does not agree with the checksum of its publisher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the checksum is not correct. It must be {expected}, but it is {actual}")]
pub struct ChecksumMismatch {
    expected: Checksum,
    actual: String,
}

/// A text is not a checksum.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{text}` is not a checksum with {digits} hexadecimal digits")]
pub struct InvalidChecksum {
    text: String,
    digits: usize,
}

/// Calculates the hash of data that arrives in parts.
pub(crate) struct Verifier {
    expected: Checksum,
    context: Context,
}

impl Verifier {
    pub(crate) fn new(expected: Checksum) -> Self {
        let algorithm = match expected {
            Checksum::Sha256(_) => &SHA256,
            Checksum::Sha1(_) => &SHA1_FOR_LEGACY_USE_ONLY,
        };
        Self {
            expected,
            context: Context::new(algorithm),
        }
    }

    pub(crate) fn update(&mut self, data: &[u8]) {
        self.context.update(data);
    }

    pub(crate) fn finish(self) -> Result<(), ChecksumMismatch> {
        let actual = self.context.finish();
        if actual.as_ref() == self.expected.bytes() {
            Ok(())
        } else {
            Err(ChecksumMismatch {
                expected: self.expected,
                actual: to_hex(actual.as_ref()),
            })
        }
    }
}

fn from_hex<const N: usize>(text: &str) -> Result<[u8; N], InvalidChecksum> {
    let digits: Option<Vec<u32>> = text.chars().map(|digit| digit.to_digit(16)).collect();
    digits
        .and_then(|digits| {
            digits
                .chunks(2)
                .map(|pair| match pair {
                    [high, low] => u8::try_from(high * 16 + low).ok(),
                    _ => None,
                })
                .collect::<Option<Vec<u8>>>()
        })
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| InvalidChecksum {
            text: text.to_owned(),
            digits: 2 * N,
        })
}

fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0xf])
        .filter_map(|digit| char::from_digit(digit.into(), 16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The examples of NIST for the text "abc".
    const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const SHA1_ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    #[test]
    fn correct_data_passes() {
        assert_eq!(Checksum::sha256(SHA256_ABC).unwrap().verify(b"abc"), Ok(()));
        assert_eq!(Checksum::sha1(SHA1_ABC).unwrap().verify(b"abc"), Ok(()));
        let uppercase = SHA256_ABC.to_uppercase();
        assert_eq!(Checksum::sha256(&uppercase), Checksum::sha256(SHA256_ABC));
    }

    #[test]
    fn changed_data_fails() {
        for checksum in [
            Checksum::sha256(SHA256_ABC).unwrap(),
            Checksum::sha1(SHA1_ABC).unwrap(),
        ] {
            for data in [&b"abd"[..], b"", b"abc ", b"ab"] {
                assert!(checksum.verify(data).is_err(), "{checksum} {data:?}");
            }
        }
    }

    #[test]
    fn the_error_shows_the_two_checksums() {
        let error = Checksum::sha1(SHA1_ABC).unwrap().verify(b"").unwrap_err();
        assert_eq!(
            error.to_string(),
            "the checksum is not correct. \
             It must be SHA-1 a9993e364706816aba3e25717850c26c9cd0d89d, \
             but it is da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
    }

    #[test]
    fn an_incorrect_text_is_not_a_checksum() {
        for text in [
            "",
            "ba78",
            SHA1_ABC,
            &SHA256_ABC[1..],
            &format!("{SHA256_ABC}00"),
            &format!(" {}", &SHA256_ABC[1..]),
            &format!("+{}", &SHA256_ABC[1..]),
            &SHA256_ABC.replace('b', "g"),
            &SHA256_ABC.replace("ba", "é"),
        ] {
            assert!(Checksum::sha256(text).is_err(), "{text}");
        }
        assert!(Checksum::sha1(SHA256_ABC).is_err());
    }
}
