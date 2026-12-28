//! The core of the game server manager.
//!
//! The core contains only pure functions and data types.
//! It does not read files, use the network, or start programs.
//! The module design is in `docs/architecture/README.md`.
#![forbid(unsafe_code)]

pub mod config;
pub mod text;
