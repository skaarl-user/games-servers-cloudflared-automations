//! Does the isolation tests of ADR 0011 on Linux.
//!
//! On Windows, the programs must be in `Program Files`. Thus, a script does the same tests there:
//! `packaging/windows/test-isolation.ps1`.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

use std::process::Command;

#[test]
fn a_hacked_game_server_reaches_only_its_own_directory() {
    let output = Command::new(env!("CARGO_BIN_EXE_gsm-isolation-test"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
