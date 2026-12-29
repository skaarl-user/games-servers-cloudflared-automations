//! Real installations on Windows. These tests change the computer.
//! Thus, they operate only on a build computer of GitHub and in Windows Sandbox.
//!
//! The steps are in `docs/setup/installation-tests.md`.

use std::{env, fs, path::Path, process::Command};

use gsm_core::config::Dns;
use gsm_net::Checksum;

use super::*;
use crate::methods::{DOWNLOAD, WINGET};

/// The arguments show the version of the program. The XNA Framework has no program.
const DEPENDENCIES: [(Dependency, &[&str]); 7] = [
    (Dependency::Java { version: 8 }, &["-version"]),
    (Dependency::Java { version: 17 }, &["-version"]),
    (Dependency::Java { version: 21 }, &["-version"]),
    (Dependency::Java { version: 25 }, &["-version"]),
    (Dependency::Cloudflared, &["--version"]),
    (Dependency::Tailscale, &["version"]),
    (Dependency::Xna, &[]),
];

/// A computer that these tests can change, without a dependency.
fn computer() -> Computer {
    let is = |name, value| env::var_os(name).is_some_and(|actual| actual == value);
    assert!(
        is("GITHUB_ACTIONS", "true") || is("USERNAME", "WDAGUtilityAccount"),
        "this test installs software. Start it only in Windows Sandbox or on GitHub Actions"
    );
    let computer = Computer::new(|name| env::var_os(name)).unwrap();
    for (dependency, _) in DEPENDENCIES {
        assert_eq!(computer.find(dependency).unwrap(), None);
    }
    computer
}

/// Starts an installed program. A program that starts is more certain than a file that exists.
fn start(program: &Path, arguments: &[&str]) {
    println!("  {}", program.display());
    if !arguments.is_empty() {
        let output = Command::new(program).args(arguments).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        for text in [output.stdout, output.stderr] {
            print!("{}", String::from_utf8_lossy(&text));
        }
    }
}

/// Installs each dependency with one method, and then installs it again with the other method.
#[tokio::test]
async fn installs_from_the_internet() {
    let computer = computer();
    let private = tempfile::tempdir().unwrap();
    let http = HttpClient::new(Dns::Quad9).unwrap();
    let dependencies = Dependencies::new(computer, http, private.path());
    let selected = [AddOn::Cloudflared, AddOn::Tailscale].into();
    for (number, (dependency, arguments)) in DEPENDENCIES.into_iter().enumerate() {
        let permitted = Permitted::new(dependency, &selected).unwrap();
        let methods = dependencies.methods(permitted).await.unwrap();
        println!("{methods:#?}");
        assert_eq!(methods.problems.len(), 0);
        let ids: Vec<_> = methods.available.iter().map(|method| &method.id).collect();
        assert_eq!(ids, [WINGET, DOWNLOAD]);
        // A person must accept the license of the XNA Framework.
        if dependency == Dependency::Xna {
            continue;
        }
        let mut order = [WINGET, DOWNLOAD];
        order.rotate_left(number % 2);
        for method in order {
            println!("{dependency:?} with `{method}`");
            let program = dependencies.install(permitted, method, |_| ()).await;
            start(&program.unwrap(), arguments);
        }
    }
}

/// Installs from files, because the Sandbox can be without internet access. A person accepts the license.
///
/// `GSM_INSTALLERS` is the directory of the files. Its file `checksums.txt` has one line for each file:
/// the SHA-256 hash and the name. The order is the order of `DEPENDENCIES`.
#[tokio::test]
async fn installs_from_files() {
    let computer = computer();
    let directory = PathBuf::from(env::var_os("GSM_INSTALLERS").unwrap());
    let checksums = fs::read_to_string(directory.join("checksums.txt")).unwrap();
    assert_eq!(checksums.lines().count(), DEPENDENCIES.len());
    let windows = PathBuf::from(env::var_os("SystemRoot").unwrap());
    let mut failures = Vec::new();
    for ((dependency, arguments), line) in DEPENDENCIES.into_iter().zip(checksums.lines()) {
        let (checksum, name) = line.split_once("  ").unwrap();
        println!("{dependency:?} from {name}");
        let file = directory.join(name);
        let checksum = Checksum::sha256(checksum).unwrap();
        let package = packages::windows(dependency);
        let result = windows_installer::install(&windows, &file, checksum, &package).await;
        match (result, computer.find(dependency)) {
            (Ok(()), Ok(Some(program))) => start(&program, arguments),
            failure => failures.push((dependency, failure)),
        }
    }
    // One run then shows all failures. A person must do each run.
    assert!(failures.is_empty(), "{failures:#?}");
}
