use std::{error::Error as StdError, io, path::PathBuf};

use crate::{ChecksumMismatch, DnsError};

/// A request or a download failed.
///
/// The messages contain the name of the host, but not the full address.
/// The reason is that the address of a redirect can contain temporary access data.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The secure connections are not available, for example because the computer has no root certificates.
    #[error("the software cannot prepare secure connections: {0}")]
    Setup(String),
    /// The software does not permit the address of the request or of a redirect.
    #[error(transparent)]
    Url(#[from] UrlError),
    /// The software found no address for the host name.
    #[error(transparent)]
    Dns(#[from] DnsError),
    /// The connection failed. Possible causes are the internet connection and an incorrect certificate.
    #[error("the connection to `{host}` failed: {reason}")]
    Connection {
        /// The name of the host.
        host: String,
        /// The technical cause.
        reason: String,
    },
    /// The host did not send its data in the time limit.
    #[error("`{host}` did not send its data in the time limit. Try again later")]
    Timeout {
        /// The name of the host.
        host: String,
    },
    /// The host did not accept the request.
    #[error("`{host}` did not accept the request. The HTTP status is {status}")]
    Status {
        /// The name of the host.
        host: String,
        /// The HTTP status, for example 404.
        status: u16,
    },
    /// The host has more data than the size limit permits.
    #[error("the data of `{host}` is larger than the limit of {max_bytes} bytes")]
    TooLarge {
        /// The name of the host.
        host: String,
        /// The size limit of the request.
        max_bytes: u64,
    },
    /// The downloaded data failed the check. The software deleted it.
    #[error("the software deleted the download from `{host}`, because {mismatch}")]
    Checksum {
        /// The name of the host.
        host: String,
        /// The two checksums.
        mismatch: ChecksumMismatch,
    },
    /// The software cannot write the file.
    #[error("the software cannot write `{}`: {source}", path.display())]
    File {
        /// The destination of the download.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
}

/// The software does not permit an address.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UrlError {
    /// The text is not an address.
    #[error("the address of the request is not correct: {0}")]
    Invalid(String),
    /// The address does not use HTTPS.
    #[error("the software does not connect to `{0}`, because the address does not use HTTPS")]
    NotHttps(String),
    /// The address contains an IP address, and not a host name.
    #[error("the software does not connect to `{0}`, because it is not a host name")]
    NotAName(String),
    /// The host sent too many redirects.
    #[error("the software does not connect to `{0}`, because there were too many redirects")]
    TooManyRedirects(String),
}

/// The error and each of its causes.
pub(crate) fn causes<'a>(
    error: &'a (dyn StdError + 'static),
) -> impl Iterator<Item = &'a (dyn StdError + 'static)> {
    std::iter::successors(Some(error), |&error| error.source())
}

/// One text with the messages of an HTTP error and its causes. It does not contain the address.
pub(crate) fn reason(error: reqwest::Error) -> String {
    let messages: Vec<_> = causes(&error.without_url())
        .map(ToString::to_string)
        .collect();
    messages.join(": ")
}
