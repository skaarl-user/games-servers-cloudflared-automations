//! The messages of the local protocol between the daemon and its clients (ADR 0001).
//!
//! A client sends a [`Request`]. The daemon answers with a [`DaemonMessage`] that has the same number.
//! The daemon also sends an [`Event`] to each client when something changes.
//!
//! [`encode`] and [`decode`] change a message into bytes and back. The crate `gsm-os` carries the bytes,
//! and it makes sure that only the same user can connect.
//!
//! ```
//! use gsm_core::message::{Command, Request, decode, encode};
//!
//! let request = Request { id: 1, command: Command::ListServers };
//! let bytes = encode(&request).unwrap();
//! assert_eq!(decode::<Request>(&bytes).unwrap(), request);
//! ```

mod codec;
mod command;
mod reply;

pub use codec::{
    DecodeError, EncodeError, MAX_MESSAGE_BYTES, Message, PROTOCOL_VERSION, decode, encode,
};
pub use command::{Command, Removal, Request};
pub use reply::{
    ActiveAddOn, AddOnState, BackupSummary, ConfigEntry, DaemonMessage, Event, GameSummary,
    MAX_LOG_LINES, PlayerSteps, Reply, ServerSummary, UpdateState, UpdateStatus, VersionSummary,
};
