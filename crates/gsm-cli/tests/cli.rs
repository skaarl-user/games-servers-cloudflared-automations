//! Tests of the program `gsm` that need no daemon.
#![allow(
    clippy::unwrap_used,
    reason = "a failure in a test function must stop the test"
)]

use std::process::{Command, Output};

fn gsm(arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gsm"));
    command.args(arguments).output().unwrap()
}

#[test]
fn shows_the_version_of_the_workspace() {
    let output = gsm(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        str::from_utf8(&output.stdout).unwrap().trim_end(),
        concat!("gsm ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn an_incorrect_name_gives_an_error() {
    // The name of a server becomes the name of a directory.
    for name in ["..", "a/b", "A", ""] {
        let output = gsm(&["create", name, "terraria"]);
        assert_eq!(output.status.code(), Some(2), "{name:?}");
    }
}
