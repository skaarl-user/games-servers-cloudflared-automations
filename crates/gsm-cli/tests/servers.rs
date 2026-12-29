//! Tests of the full software: the real programs `gsm`, `gsmd`, and `gsm-launcher` with an artificial game server.
//!
//! The game server is this test program itself with a different name. The software finds it in an artificial Steam
//! library, because the real servers are not a part of the repository.
//!
//! On Windows, the isolation needs programs in `Program Files`. Thus, a script does similar tests with the real
//! servers there: `packaging/windows/test-servers.ps1`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failure in a test function must stop the test"
)]
#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
mod linux {
    pub mod game_server;
    pub mod scenarios;
    pub mod user;
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    use std::{env, process::exit, thread};

    use linux::{game_server, scenarios, user};

    if env::args()
        .next()
        .is_some_and(|name| name.ends_with(user::PROGRAM))
    {
        return game_server::run();
    }
    // `cargo test NAME` gives a part of the names of the tests.
    let filter = env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    let is_selected = |name: &str| filter.as_ref().is_none_or(|filter| name.contains(filter));
    let tests: Vec<_> = scenarios::ALL
        .into_iter()
        .filter(|(name, _)| is_selected(name))
        .map(|(name, test)| {
            (
                name,
                thread::Builder::new()
                    .name(name.to_owned())
                    .spawn(test)
                    .unwrap(),
            )
        })
        .collect();
    println!("running {} tests", tests.len());
    let mut has_failed = false;
    for (name, test) in tests {
        let is_correct = test.join().is_ok();
        has_failed |= !is_correct;
        println!(
            "test {name} ... {}",
            if is_correct { "ok" } else { "FAILED" }
        );
    }
    exit(has_failed.into());
}
