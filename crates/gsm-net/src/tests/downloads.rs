//! A file is at its destination only after the check.

use std::{fs, future::Future, path::Path};

use gsm_core::config::Dns;
use tempfile::TempDir;

use super::{
    NONE, SHORT, normal_client,
    server::{FileServer, Output, Quad9Server, ok, this_computer},
    settings,
};
use crate::{Checksum, Download, Error, HttpClient, client::Settings};

const DATA: &[u8] = b"abc";
const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

fn file(url: String) -> Download {
    Download {
        url,
        checksum: Checksum::sha256(SHA256).unwrap(),
        max_bytes: 100,
    }
}

fn names_in(directory: &Path) -> Vec<String> {
    let entries = fs::read_dir(directory).unwrap();
    entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[tokio::test]
async fn a_verified_file_goes_to_its_destination() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |_| ok(DATA)).await;
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("server.jar");

    for checksum in [Checksum::sha256(SHA256), Checksum::sha1(SHA1)] {
        fs::write(&destination, "old").unwrap();
        let file = Download {
            checksum: checksum.unwrap(),
            ..file(files.url("/server.jar"))
        };
        let mut progress = Vec::new();
        client
            .download(&file, &destination, |step| progress.push(step))
            .await
            .unwrap();
        assert_eq!(fs::read(&destination).unwrap(), DATA);
        assert_eq!(names_in(directory.path()), ["server.jar"]);
        let last = progress.last().unwrap();
        assert_eq!((last.received, last.total), (3, Some(3)));
    }
}

/// Another user of the computer cannot read or change the file.
#[cfg(unix)]
#[tokio::test]
async fn the_file_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |_| ok(DATA)).await;
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("server.jar");
    client
        .download(&file(files.url("/")), &destination, |_| ())
        .await
        .unwrap();
    let mode = fs::metadata(&destination).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[tokio::test]
async fn a_failure_changes_nothing() {
    let quad9 = Quad9Server::start(this_computer).await;
    let settings = Settings {
        idle_time: SHORT,
        ..settings([quad9.address; 2])
    };
    let client = HttpClient::with_settings(Dns::Quad9, &settings).unwrap();
    let files = FileServer::start("files.test", |path| match path {
        "/changed" => ok(b"abd"),
        "/longer" => ok(b"abcd"),
        "/empty" => ok(b""),
        "/large" => ok(&[b'a'; 101]),
        "/large-chunked" => {
            let head = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n";
            Output::Stop(format!("{head}65\r\n{}\r\n", "a".repeat(101)).into_bytes())
        }
        // The connection closes after the correct data, but before the reported end.
        "/closed" => Output::Close(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nabc".to_vec()),
        "/stopped" => Output::Stop(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nabc".to_vec()),
        _ => Output::Close(b"HTTP/1.1 404 Not Found\r\ncontent-length: 3\r\n\r\nabc".to_vec()),
    })
    .await;

    for (path, expected) in [
        ("/changed", "Checksum"),
        ("/longer", "Checksum"),
        ("/empty", "Checksum"),
        ("/large", "TooLarge"),
        ("/large-chunked", "TooLarge"),
        ("/closed", "Connection"),
        ("/stopped", "Timeout"),
        ("/unknown", "Status"),
    ] {
        let directory = TempDir::new().unwrap();
        let file = file(files.url(path));

        let absent = directory.path().join("absent");
        let error = client.download(&file, &absent, |_| ()).await.unwrap_err();
        assert!(
            format!("{error:?}").starts_with(expected),
            "{path}: {error:?}"
        );
        assert_eq!(names_in(directory.path()), NONE, "{path}");

        let present = directory.path().join("present");
        fs::write(&present, "old").unwrap();
        client.download(&file, &present, |_| ()).await.unwrap_err();
        assert_eq!(fs::read(&present).unwrap(), b"old", "{path}");
        assert_eq!(names_in(directory.path()), ["present"], "{path}");
    }
}

#[tokio::test]
async fn a_stopped_download_leaves_no_file() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |_| {
        Output::Stop(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nabc".to_vec())
    })
    .await;
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("server.jar");
    let file = file(files.url("/"));

    let (started, start) = tokio::sync::oneshot::channel();
    let mut started = Some(started);
    let download = client.download(&file, &destination, |_| {
        if let Some(started) = started.take() {
            started.send(names_in(directory.path())).unwrap();
        }
    });
    tokio::select! {
        result = download => panic!("{result:?}"),
        names = start => {
            let names = names.unwrap();
            assert!(names.len() == 1 && names[0].starts_with(".download-"), "{names:?}");
        }
    }
    assert_eq!(names_in(directory.path()), NONE);
}

#[tokio::test]
async fn an_incorrect_destination_is_an_error() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |_| ok(DATA)).await;
    let directory = TempDir::new().unwrap();
    let file = file(files.url("/"));
    // The directory is absent, and the destination is a directory.
    let absent = directory.path().join("absent/server.jar");
    for destination in [absent.as_path(), directory.path()] {
        match client.download(&file, destination, |_| ()).await {
            Err(Error::File { path, .. }) => assert_eq!(path, destination),
            result => panic!("{}: {result:?}", destination.display()),
        }
    }
}

/// The daemon must be able to start a download in a separate task.
#[test]
fn a_task_can_do_the_download() {
    fn is_send(_: impl Future + Send) {}
    let client = HttpClient::with_settings(Dns::System, &Settings::PRODUCT).unwrap();
    let file = file(String::new());
    is_send(client.download(&file, Path::new("server.jar"), |_| ()));
}
