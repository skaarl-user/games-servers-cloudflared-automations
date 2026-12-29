use std::{error::Error, fmt};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{DaemonMessage, Request};

/// The version of the local protocol. Increase it when a message changes.
///
/// After an update, a client and a daemon of different versions can operate at the same time.
pub const PROTOCOL_VERSION: u32 = 1;

/// The maximum size of one message.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// A message that [`encode`] and [`decode`] accept.
pub trait Message: Serialize + DeserializeOwned + sealed::Sealed {}

impl Message for Request {}
impl Message for DaemonMessage {}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Request {}
    impl Sealed for super::DaemonMessage {}
}

#[derive(Serialize)]
struct Outgoing<'a, T> {
    protocol: u32,
    message: &'a T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Incoming<T> {
    #[serde(rename = "protocol")]
    _protocol: u32,
    message: T,
}

/// Only the version. A different version can have different fields, so this type permits all fields.
#[derive(Deserialize)]
struct Header {
    protocol: u32,
}

/// The message cannot become bytes.
#[derive(Debug)]
#[non_exhaustive]
pub enum EncodeError {
    /// The message is larger than [`MAX_MESSAGE_BYTES`].
    TooLarge,
    /// The message contains a value that JSON does not support.
    NotPermitted(serde_json::Error),
}

/// The bytes are not a permitted message.
#[derive(Debug)]
#[non_exhaustive]
pub enum DecodeError {
    /// The message is larger than [`MAX_MESSAGE_BYTES`].
    TooLarge,
    /// The other program uses this different version of the protocol.
    DifferentVersion(u32),
    /// The message has an incorrect syntax, an unknown field, or an unknown value.
    NotPermitted(serde_json::Error),
}

const TOO_LARGE: &str = "the message is larger than 1 MiB";

impl fmt::Display for EncodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str(TOO_LARGE),
            Self::NotPermitted(_) => formatter.write_str("the message contains an incorrect value"),
        }
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str(TOO_LARGE),
            Self::DifferentVersion(version) => write!(
                formatter,
                "the other program uses version {version} of the protocol, and this program uses \
                 version {PROTOCOL_VERSION}. Close all programs of this software, and start them again"
            ),
            Self::NotPermitted(_) => formatter.write_str("the message is not permitted"),
        }
    }
}

impl Error for EncodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotPermitted(error) => Some(error),
            Self::TooLarge => None,
        }
    }
}

impl Error for DecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotPermitted(error) => Some(error),
            Self::TooLarge | Self::DifferentVersion(_) => None,
        }
    }
}

/// Changes a message into bytes.
///
/// # Errors
///
/// Returns an error if the message is too large.
pub fn encode<T: Message>(message: &T) -> Result<Vec<u8>, EncodeError> {
    let bytes = serde_json::to_vec(&Outgoing {
        protocol: PROTOCOL_VERSION,
        message,
    })
    .map_err(EncodeError::NotPermitted)?;
    if bytes.len() > MAX_MESSAGE_BYTES {
        Err(EncodeError::TooLarge)
    } else {
        Ok(bytes)
    }
}

/// Changes bytes into a message, and examines the version and each field.
///
/// # Errors
///
/// Returns an error if the bytes are not exactly one permitted message. Close the connection then.
pub fn decode<T: Message>(bytes: &[u8]) -> Result<T, DecodeError> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(DecodeError::TooLarge);
    }
    let header: Header = serde_json::from_slice(bytes).map_err(DecodeError::NotPermitted)?;
    if header.protocol != PROTOCOL_VERSION {
        return Err(DecodeError::DifferentVersion(header.protocol));
    }
    let incoming: Incoming<T> = serde_json::from_slice(bytes).map_err(DecodeError::NotPermitted)?;
    Ok(incoming.message)
}
