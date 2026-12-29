//! The core of the game server manager.
//!
//! The core contains only pure functions and data types.
//! It does not read files, use the network, or start programs.
//! The module design is in `docs/architecture/README.md`.
#![forbid(unsafe_code)]

pub mod addon;
pub mod config;
pub mod dependency;
pub mod game;
pub mod message;
pub mod server;
pub mod text;
