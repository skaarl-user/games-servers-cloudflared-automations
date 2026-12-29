//! The configuration layers of ADR 0008.
//!
//! [`resolve()`] combines the defaults in the program with the override files of two directories.
//! An override file replaces only the values that it contains.
//!
//! ```
//! use gsm_core::config::{Layer, LogLevel, SourceFile, resolve};
//!
//! let file = SourceFile {
//!     layer: Layer::User,
//!     relative_path: "daemon.d/50-gui.conf".to_owned(),
//!     display_path: "/home/user/.config/gsm/daemon.d/50-gui.conf".to_owned(),
//!     text: "log_level = 'debug'".to_owned(),
//! };
//! let resolved = resolve(vec![file], &[]).unwrap();
//! assert_eq!(resolved.config().daemon.log_level, LogLevel::Debug);
//! ```

mod edit;
mod error;
mod key;
mod place;
mod resolve;
mod settings;

pub use edit::ClientValue;
pub use error::ConfigError;
pub use key::Key;
pub use place::is_override_file;
pub use resolve::{Entry, Layer, Resolved, Source, SourceFile, resolve};
pub use settings::{
    Access, AddOn, Addons, Channel, Config, Daemon, Dns, GameId, LogLevel, MemoryMib, Network,
    PlayerPort, Server, ServerName, SettingId, SettingValue, Updates,
};
