//! The format of the game definitions (ADR 0006).
//!
//! A [`GameDefinition`] describes one game as data. [`GameDefinition::plan_start`] combines it with the
//! values of one game server, and gives the program, the arguments, and the files for the daemon.
//! The core contains no special code for one game.

mod definition;
mod path;
mod plan;
mod properties;
mod setting;
mod template;
mod version;

pub use definition::{
    AccessControl, Agreement, ConsoleEncoding, GameDefinition, Outgoing, Platform, Port, Program,
    Ready, Runtime, ServerFile, Source, Start, Stop, VersionRule,
};
pub use path::RelativePath;
pub use plan::{StartError, StartInput, StartPlan};
pub use properties::PropertyName;
pub use setting::{Choice, Setting, SettingKind};
pub use template::{Placeholder, Template};
pub use version::Version;
