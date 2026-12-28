//! The network client of the game server manager (ADR 0009).
//!
//! All requests of the software use the [`HttpClient`] of this crate:
//!
//! - It finds each address through Quad9 with DNS over HTTPS. The user can select the operating system instead.
//!   It never changes to a different resolver itself.
//! - It uses only HTTPS, also after a redirect. It does not connect to this computer or to the local network.
//! - Each request has a time limit and a size limit.
//! - [`HttpClient::download`] supplies a file only after the check of its [`Checksum`].
//!   No function disables a check.
//!
//! The functions need a `tokio` runtime with its network and time functions.
//!
//! ```no_run
//! use gsm_core::config::Dns;
//! use gsm_net::{Checksum, Download, HttpClient};
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let client = HttpClient::new(Dns::Quad9)?;
//! let archive = Download {
//!     url: "https://example.com/server.zip".to_owned(),
//!     checksum: Checksum::sha256("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")?,
//!     max_bytes: 100_000_000,
//! };
//! client
//!     .download(&archive, "downloads/server.zip".as_ref(), |progress| {
//!         println!("{} bytes", progress.received);
//!     })
//!     .await?;
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_types,
    reason = "ADR 0009: this crate is the only user of `reqwest`"
)]

mod checksum;
mod client;
mod dns;
mod download;
mod error;
#[cfg(test)]
mod tests;

pub use checksum::{Checksum, ChecksumMismatch, InvalidChecksum};
pub use client::HttpClient;
pub use dns::DnsError;
pub use download::{Download, Progress};
pub use error::{Error, UrlError};
