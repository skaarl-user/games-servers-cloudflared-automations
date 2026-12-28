//! Tests of the program `gsm` as a user starts it.
#![allow(
    clippy::unwrap_used,
    reason = "a failure in a test function must stop the test"
)]

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

/// Starts `gsm` with an empty environment that has only the configuration directories.
///
/// On Linux, the directory for the computer is always `/etc/gsm`. These tests expect that it does not exist.
fn gsm(config: &Path, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gsm"));
    if cfg!(windows) {
        command
            .env("APPDATA", config)
            .env("ProgramData", config.join("computer"));
    } else {
        command.env_clear().env("XDG_CONFIG_HOME", config);
    }
    command.args(arguments).output().unwrap()
}

fn write_user_file(config: &Path, relative: &str, text: &str) -> String {
    let base = config.join("gsm");
    let base = if cfg!(windows) {
        base.join("config")
    } else {
        base
    };
    let path = relative.split('/').fold(base, |path, part| path.join(part));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path.display().to_string()
}

fn text(bytes: &[u8]) -> &str {
    str::from_utf8(bytes).unwrap()
}

#[test]
fn shows_the_version_of_the_workspace() {
    let config = tempfile::tempdir().unwrap();
    let output = gsm(config.path(), &["--version"]);
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout).trim_end(),
        concat!("gsm ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn shows_the_defaults_without_override_files() {
    let config = tempfile::tempdir().unwrap();
    let output = gsm(config.path(), &["config", "show", "--sources"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("dns = \"quad9\"  # default\n"));
}

#[test]
fn shows_the_file_of_each_value() {
    let config = tempfile::tempdir().unwrap();
    let path = write_user_file(
        config.path(),
        "updates.d/50-gui.conf",
        "# A comment\nchannel = 'rc'\n",
    );
    let output = gsm(config.path(), &["config", "show", "--sources"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains(&format!("channel = \"rc\"  # {path}:2\n")));

    let output = gsm(config.path(), &["config", "show"]);
    assert!(text(&output.stdout).contains("channel = \"rc\"\n"));
}

#[test]
fn an_incorrect_value_gives_an_error_and_no_configuration() {
    let config = tempfile::tempdir().unwrap();
    let path = write_user_file(config.path(), "network.d/50-gui.conf", "dns = 'fast'\n");
    let output = gsm(config.path(), &["config", "show"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), "");
    assert!(text(&output.stderr).contains(&format!("{path}:1: `network.dns`: ")));
}
