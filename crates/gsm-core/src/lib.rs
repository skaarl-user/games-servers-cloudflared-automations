//! The core of the game server manager.
//!
//! The core contains only pure functions and data types.
//! It does not read files, use the network, or start programs.
//! The module design is in `docs/architecture/README.md`.
#![forbid(unsafe_code)]

pub mod config;

// The core logic thread of Session 4 adds these modules. Only that thread changes this file.
// pub mod addon;   The add-on data and the comparison with a game.
// pub mod game;    The format of the game definitions.
// pub mod message; The messages of the local protocol, and the type `Secret`.
// pub mod server;  The server states and the function `step`.
