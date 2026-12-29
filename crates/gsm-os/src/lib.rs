//! The functions that use the operating system directly.
//!
//! - [`background`] starts the daemon.
//! - [`isolation`] starts a game server that cannot reach the files, the programs, and the network of the user.
//! - [`launcher`] contains the functions of the program `gsm-launcher`, which operates in the isolation.
//! - [`relay`] carries the traffic of the players into the isolation.
//! - [`local`] is the connection between the daemon and its clients.
//! - [`private`] keeps files that only the user can read.
//! - [`server_directory`] handles the files of a game server as hostile data.
//! - `final_path` gives the path of an open file without links. Only Windows has it.
//! - `registry_text_of_user` reads a text from the Windows registry.
//! - `on_end_of_session` lets the daemon stop its servers when the user signs out of Windows.
//!
//! This is the only crate that can contain `unsafe` code (ADR 0010). Only the Windows functions need it.
#![cfg_attr(not(windows), forbid(unsafe_code))]

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("the software supports only Windows and Linux");

pub mod background;
pub mod isolation;
pub mod launcher;
pub mod local;
pub mod private;
pub mod relay;
pub mod server_directory;

#[cfg(all(windows, feature = "isolation-test"))]
#[expect(unsafe_code, reason = "the attacks call Windows functions")]
pub mod attack;
mod channel;
#[cfg(any(windows, test))]
mod formats;
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "the standard library does not have these functions (ADR 0010)"
)]
mod system;
mod unique;

#[cfg(windows)]
pub use system::{final_path, on_end_of_session, registry_text_of_user};
