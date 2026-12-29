//! Tests of the public interface. Small scripts replace the package managers, so these tests need Linux.
#![cfg(target_os = "linux")]

use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    time::Duration,
};

use gsm_core::{config::Dns, dependency::InstallationStart};
use gsm_net::Checksum;
use tempfile::TempDir;

use super::{computer::tests::put, *};
use crate::publisher::Installer;

const WINGET_PATH: &str = "Users/user/AppData/Local/Microsoft/WindowsApps/winget.exe";
const MSIEXEC_PATH: &str = "Windows/System32/msiexec.exe";
const CLOUDFLARED_PATH: &str = "Program Files (x86)/cloudflared/cloudflared.exe";

fn script(root: &TempDir, path: &str, text: &str) {
    let path = root.path().join(path);
    put(
        &path,
        &format!("#!/bin/sh\ncd '{}'\n{text}\n", root.path().display()),
    );
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

fn dependencies(root: &TempDir, computer: Computer) -> Dependencies {
    let http = HttpClient::new(Dns::System).unwrap();
    Dependencies::new(computer, http, &root.path().join("private"))
}

fn all(dependency: Dependency) -> Permitted {
    Permitted::new(dependency, &[AddOn::Cloudflared, AddOn::Tailscale].into()).unwrap()
}

#[test]
fn an_add_on_that_is_not_selected_gets_no_dependency() {
    let none = BTreeSet::new();
    for dependency in [Dependency::Cloudflared, Dependency::Tailscale] {
        let error = Permitted::new(dependency, &none).unwrap_err();
        assert!(matches!(error, Error::NotSelected(_)));
    }
    // The other add-ons have no dependency. Thus, they permit nothing.
    let others = [AddOn::Tailscale, AddOn::Upnp, AddOn::Dmz].into();
    assert!(Permitted::new(Dependency::Cloudflared, &others).is_err());
    assert!(Permitted::new(Dependency::Tailscale, &others).is_ok());
    // A game server needs these dependencies also in "Server Manager only" mode.
    for dependency in [Dependency::Java { version: 25 }, Dependency::Xna] {
        assert!(Permitted::new(dependency, &none).is_ok());
    }
}

#[tokio::test]
async fn arch_linux_shows_the_command_and_does_not_start_it() {
    let root = tempfile::tempdir().unwrap();
    let dependencies = dependencies(&root, Computer::linux(root.path()));
    let java = all(Dependency::Java { version: 25 });

    let methods = dependencies.methods(java).await.unwrap();
    assert_eq!((methods.available.len(), methods.problems.len()), (0, 0));
    let error = dependencies.install(java, "pacman", |_| ()).await;
    assert!(matches!(error, Err(Error::UnknownMethod(_))));

    script(
        &root,
        "usr/bin/pacman",
        r#"echo "$LC_ALL $*" >> calls
        [ "$2" = extra/jre25-openjdk-headless ] || { echo "error: package '$2' was not found" >&2; exit 1; }
        echo 'Version         : 25.0.5.1.u2-1'"#,
    );
    let methods = dependencies.methods(java).await.unwrap();
    assert_eq!(methods.problems.len(), 0);
    let [method] = &methods.available[..] else {
        panic!("{methods:?}");
    };
    assert_eq!(method.id, "pacman");
    assert_eq!(method.version.as_deref(), Some("25.0.5.1.u2-1"));
    assert!(method.recommended && method.needs_administrator);
    let command = "sudo pacman -S extra/jre25-openjdk-headless";
    assert_eq!(
        method.start,
        InstallationStart::User {
            command: command.to_owned()
        }
    );
    let error = dependencies.install(java, "pacman", |_| ()).await;
    assert!(matches!(error, Err(Error::StartedByUser(shown)) if shown == command));

    // Arch Linux does not have this version.
    let java_16 = all(Dependency::Java { version: 16 });
    let methods = dependencies.methods(java_16).await.unwrap();
    assert_eq!(methods.available.len(), 0);
    assert!(matches!(methods.problems[..], [Error::NoPackage { .. }]));

    let calls = fs::read_to_string(root.path().join("calls")).unwrap();
    assert_eq!(
        calls,
        "C -Si extra/jre25-openjdk-headless\nC -Si extra/jre16-openjdk-headless\n"
    );
    let error = dependencies.methods(all(Dependency::Xna)).await;
    assert!(matches!(error, Err(Error::NotNecessary(_))));
}

#[tokio::test]
async fn winget_installs_and_the_software_finds_the_program() {
    let root = tempfile::tempdir().unwrap();
    let dependencies = dependencies(&root, Computer::windows(root.path()));
    let cloudflared = all(Dependency::Cloudflared);
    let install = async || dependencies.install(cloudflared, "winget", |_| ()).await;

    assert!(matches!(install().await, Err(Error::UnknownMethod(_))));
    let error = dependencies.install(cloudflared, "choco", |_| ()).await;
    assert!(matches!(error, Err(Error::UnknownMethod(_))));

    // The program tells that all is correct, but it installs nothing.
    script(&root, WINGET_PATH, "exit 0");
    assert!(matches!(install().await, Err(Error::NotFound(_))));

    script(&root, WINGET_PATH, "exit 3");
    let error = install().await.unwrap_err();
    assert!(matches!(
        error,
        Error::Installation(Failure::Code {
            program: "winget",
            ..
        })
    ));

    script(
        &root,
        WINGET_PATH,
        &format!("mkdir -p \"$(dirname '{CLOUDFLARED_PATH}')\"; echo > '{CLOUDFLARED_PATH}'"),
    );
    assert_eq!(install().await.unwrap(), root.path().join(CLOUDFLARED_PATH));
}

#[tokio::test]
async fn winget_gives_the_newest_version() {
    let root = tempfile::tempdir().unwrap();
    let user_data = root.path().join("Users/user/AppData/Local");
    assert_eq!(winget::find(&user_data), None);
    script(
        &root,
        WINGET_PATH,
        r#"echo "$*" >> calls; printf 'Versão\n------\n2026.12.2\n2026.12.1\n'"#,
    );
    let program = winget::find(&user_data).unwrap();
    let package = packages::windows(Dependency::Cloudflared);
    let version = winget::newest(&program, &package).await.unwrap();
    assert_eq!(version, "2026.12.2");
    assert_eq!(
        fs::read_to_string(root.path().join("calls")).unwrap(),
        "show --versions --id Cloudflare.cloudflared --exact --source winget --disable-interactivity\n"
    );
    script(&root, WINGET_PATH, "exit 1");
    let error = winget::newest(&program, &package).await.unwrap_err();
    assert!(matches!(error, Error::Installation(_)));
}

#[test]
fn the_first_method_that_operates_is_the_recommendation() {
    let package = packages::windows(Dependency::Tailscale);
    let winget = || Ok(methods::winget(&package, "1.106.6".to_owned()));
    let problem = || Err(Error::Installation(Failure::Download));
    let download = || {
        Ok(methods::download(
            &package,
            Installer {
                version: "1.106.6".to_owned(),
                file_name: "x.msi".to_owned(),
                download: gsm_net::Download {
                    url: "https://pkgs.tailscale.com/stable/x.msi".to_owned(),
                    checksum: Checksum::sha256(&"0".repeat(64)).unwrap(),
                    max_bytes: 1,
                },
            },
        ))
    };
    for (results, expected, problems) in [
        (vec![winget(), download()], &["winget", "download"][..], 0),
        (vec![problem(), download()], &["download"], 1),
        (vec![winget(), problem()], &["winget"], 1),
        (vec![problem(), problem()], &[], 2),
    ] {
        let methods = Methods::new(results);
        let ids: Vec<_> = methods
            .available
            .iter()
            .map(|method| method.id.as_str())
            .collect();
        assert_eq!(ids, expected);
        assert_eq!(methods.problems.len(), problems);
        let recommended = methods.available.iter().map(|method| method.recommended);
        assert!(recommended.eq((0..expected.len()).map(|number| number == 0)));
    }
    let source = download().unwrap().source;
    assert_eq!(
        source,
        "The installer of the publisher from `pkgs.tailscale.com`"
    );
}

#[tokio::test]
async fn windows_installer_gets_only_a_verified_file() {
    let root = tempfile::tempdir().unwrap();
    let windows = root.path().join("Windows");
    let file = root.path().join("private/installer.msi");
    let package = packages::windows(Dependency::Cloudflared);
    // The example of NIST for the text "abc".
    let checksum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let checksum = Checksum::sha256(checksum).unwrap();
    let install = async || windows_installer::install(&windows, &file, checksum, &package).await;
    script(
        &root,
        MSIEXEC_PATH,
        r#"echo "$*" >> calls; exit $(cat code)"#,
    );

    put(&root.path().join("code"), "0");
    put(&file, "abd");
    assert!(matches!(install().await, Err(Error::Changed(_))));
    assert!(!root.path().join("calls").exists());

    put(&file, "abc");
    install().await.unwrap();
    let calls = fs::read_to_string(root.path().join("calls")).unwrap();
    assert_eq!(
        calls,
        format!("/i {} /passive /norestart\n", file.display())
    );
    put(&root.path().join("code"), "67");
    let error = install().await.unwrap_err();
    assert_eq!(error.to_string(), "`msiexec` failed with the code 67");
}

/// A sudden stop of an installer could damage the computer.
#[tokio::test]
async fn an_installation_continues_without_its_caller() {
    let root = tempfile::tempdir().unwrap();
    let dependencies = dependencies(&root, Computer::windows(root.path()));
    let cloudflared = all(Dependency::Cloudflared);
    script(
        &root,
        WINGET_PATH,
        "echo > started; while [ ! -e continue ]; do sleep 0.01; done; echo > ended",
    );
    let exists = |name: &str| root.path().join(name).exists();
    let wait = async |name: &str| {
        while !exists(name) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        result = dependencies.install(cloudflared, "winget", |_| ()) => panic!("{result:?}"),
        () = wait("started") => {}
    }
    let error = dependencies.install(cloudflared, "winget", |_| ()).await;
    assert!(matches!(error, Err(Error::InProgress)));
    put(&root.path().join("continue"), "");
    wait("ended").await;
    while matches!(
        dependencies.install(cloudflared, "winget", |_| ()).await,
        Err(Error::InProgress)
    ) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[test]
fn deletes_only_its_own_directory() {
    let root = tempfile::tempdir().unwrap();
    let dependencies = dependencies(&root, Computer::windows(root.path()));
    let private = root.path().join("private");
    let other = root.path().join("other");
    put(&private.join("token"), "secret");
    put(&other.join("world"), "world");
    put(&private.join("dependency-installer/old/x.msi"), "old");
    std::os::unix::fs::symlink(&other, private.join("dependency-installer/link")).unwrap();

    for _ in 0..2 {
        prepare(&dependencies.directory).unwrap();
        let own = private.join("dependency-installer");
        assert_eq!(fs::read_dir(&own).unwrap().count(), 0);
        let mode = fs::metadata(&own).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    assert_eq!(fs::read(private.join("token")).unwrap(), b"secret");
    assert_eq!(fs::read(other.join("world")).unwrap(), b"world");
}
