//! The client uses only HTTPS, host names, and the limits of each request.

use std::{process::Command, time::Duration};

use gsm_core::config::Dns;
use tokio::time::timeout;

use super::{
    NONE, SHORT, client, normal_client,
    server::{Authority, FileServer, Output, Quad9Server, ok, redirect, this_computer},
    settings,
};
use crate::{Error, HttpClient, UrlError, client::Settings};

#[tokio::test]
async fn a_request_gives_the_data() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |_| ok(b"data")).await;
    // The size limit is the exact size.
    let data = client.fetch(&files.url("/list.json"), 4).await.unwrap();
    assert_eq!(data, b"data");

    let requests = files.requests();
    assert!(requests[0].starts_with("get /list.json http/1.1\r\n"));
    assert!(requests[0].contains("\r\nuser-agent: gsm\r\n"));
}

/// A proxy could find the addresses itself, and it could see the requests.
#[test]
fn the_client_ignores_the_proxy_settings() {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::requests::a_request_gives_the_data"])
        .envs(
            ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
                .map(|name| (name, "http://127.0.0.1:1")),
        )
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();
    let output = String::from_utf8_lossy(&status.stdout);
    assert!(output.contains("1 passed"), "{output}");
}

#[tokio::test]
async fn an_address_must_use_https_and_a_name() {
    let (quad9, client) = normal_client().await;
    let not_https = |host: &str| UrlError::NotHttps(host.to_owned());
    let not_a_name = |host: &str| UrlError::NotAName(host.to_owned());
    for (url, expected) in [
        ("http://files.test/", not_https("files.test")),
        ("ftp://files.test/", not_https("files.test")),
        ("file:///etc/passwd", not_https("")),
        ("https://127.0.0.1/", not_a_name("127.0.0.1")),
        ("https://9.9.9.9/", not_a_name("9.9.9.9")),
        // Different texts for the same IP address.
        ("https://2130706433/", not_a_name("127.0.0.1")),
        ("https://0x7f.1/", not_a_name("127.0.0.1")),
        ("https://[::1]/", not_a_name("[::1]")),
    ] {
        match client.fetch(url, 100).await {
            Err(Error::Url(error)) => assert_eq!(error, expected, "{url}"),
            result => panic!("{url}: {result:?}"),
        }
    }
    for url in ["", "files.test", "https://", "/list.json"] {
        let result = client.fetch(url, 100).await;
        assert!(
            matches!(result, Err(Error::Url(UrlError::Invalid(_)))),
            "{url}: {result:?}"
        );
    }
    assert_eq!(quad9.names(), NONE);
}

#[tokio::test]
async fn a_redirect_has_the_same_rules() {
    let (quad9, client) = normal_client().await;
    for (address, expected) in [
        (
            "http://second.test/",
            UrlError::NotHttps("second.test".to_owned()),
        ),
        (
            "https://192.168.1.1/",
            UrlError::NotAName("192.168.1.1".to_owned()),
        ),
        (
            "https://",
            UrlError::Invalid("the redirect of `files.test`".to_owned()),
        ),
    ] {
        let files = FileServer::start("files.test", move |_| redirect(address)).await;
        match client.fetch(&files.url("/"), 100).await {
            Err(Error::Url(error)) => assert_eq!(error, expected),
            result => panic!("{address}: {result:?}"),
        }
    }
    assert!(!quad9.names().contains(&"second.test. IN A".to_owned()));
}

#[tokio::test]
async fn a_second_host_does_not_see_the_first_address() {
    let (_quad9, client) = normal_client().await;
    let second = FileServer::start("second.test", |_| ok(b"data")).await;
    let address = second.url("/file");
    let first = FileServer::start("first.test", move |_| redirect(&address)).await;

    let data = client.fetch(&first.url("/secret"), 100).await.unwrap();
    assert_eq!(data, b"data");
    assert!(!second.requests()[0].contains("first.test"));
}

#[tokio::test]
async fn the_number_of_redirects_has_a_limit() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |path| match path {
        "/0" => ok(b"data"),
        path => {
            let number: usize = path[1..].parse().unwrap();
            redirect(&format!("/{}", number - 1))
        }
    })
    .await;
    assert_eq!(client.fetch(&files.url("/5"), 100).await.unwrap(), b"data");
    let result = client.fetch(&files.url("/6"), 100).await;
    assert!(
        matches!(result, Err(Error::Url(UrlError::TooManyRedirects(_)))),
        "{result:?}"
    );
}

#[tokio::test]
async fn an_unknown_certificate_stops_the_request() {
    let quad9 = Quad9Server::start(this_computer).await;
    let test_client = client([quad9.address; 2]);
    let unknown = FileServer::with_authority(&Authority::new(), "files.test", |_| ok(b"")).await;
    let known = FileServer::start("files.test", |_| ok(b"")).await;
    // The certificates of the operating system do not contain our test certificate.
    let product = HttpClient::with_settings(
        Dns::System,
        &Settings {
            is_permitted: |_| true,
            ..Settings::PRODUCT
        },
    )
    .unwrap();
    let localhost = FileServer::start("localhost", |_| ok(b"")).await;

    for (client, url) in [
        (&test_client, unknown.url("/")),
        // The certificate has a different name.
        (
            &test_client,
            format!("https://second.test:{}/", known.port()),
        ),
        (&product, localhost.url("/")),
    ] {
        match client.fetch(&url, 100).await {
            Err(Error::Connection { reason, .. }) => {
                assert!(reason.contains("certificate"), "{reason}");
            }
            result => panic!("{url}: {result:?}"),
        }
    }
    for server in [unknown, known, localhost] {
        assert_eq!(server.requests(), NONE);
    }
}

#[tokio::test]
async fn the_data_has_a_size_limit() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |path| match path {
        // The client does not wait for the data.
        "/reported" => Output::Stop(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\n".to_vec()),
        // The host does not report the size.
        _ => Output::Stop(
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n3\r\n123\r\n2\r\n45\r\n"
                .to_vec(),
        ),
    })
    .await;
    for path in ["/reported", "/chunked"] {
        let result = client.fetch(&files.url(path), 4).await;
        assert!(
            matches!(result, Err(Error::TooLarge { max_bytes: 4, .. })),
            "{path}: {result:?}"
        );
    }
}

#[tokio::test]
async fn a_request_has_a_time_limit() {
    let quad9 = Quad9Server::start(this_computer).await;
    let files = FileServer::start("files.test", |path| match path {
        "/no-answer" => Output::Stop(Vec::new()),
        _ => Output::Stop(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nda".to_vec()),
    })
    .await;
    let normal = || settings([quad9.address; 2]);
    let total = Settings {
        fetch_time: SHORT,
        ..normal()
    };
    let idle = Settings {
        idle_time: SHORT,
        ..normal()
    };
    for settings in [total, idle] {
        let client = HttpClient::with_settings(Dns::Quad9, &settings).unwrap();
        for path in ["/no-answer", "/part"] {
            let url = files.url(path);
            // The other limits are longer than this time.
            let result = timeout(Duration::from_secs(20), client.fetch(&url, 100)).await;
            assert!(
                matches!(result, Ok(Err(Error::Timeout { .. }))),
                "{path}: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn only_the_status_200_is_correct() {
    let (_quad9, client) = normal_client().await;
    let files = FileServer::start("files.test", |path| {
        let head = format!("HTTP/1.1 {}\r\ncontent-length: 4\r\n\r\ndata", &path[1..]);
        Output::Close(head.into_bytes())
    })
    .await;
    for expected in [206, 304, 404, 500] {
        let url = files.url(&format!("/{expected}"));
        match client.fetch(&url, 100).await {
            Err(Error::Status { host, status }) => {
                assert_eq!((host.as_str(), status), ("files.test", expected));
            }
            result => panic!("{expected}: {result:?}"),
        }
    }
}

/// GitHub puts temporary access data into the address of a redirect.
#[tokio::test]
async fn an_error_does_not_show_the_full_address() {
    let (_quad9, client) = normal_client().await;
    let address = "https://second.test:1/file?password=secret";
    let files = FileServer::start("files.test", move |_| redirect(address)).await;
    let error = client.fetch(&files.url("/"), 100).await.unwrap_err();
    assert!(
        !format!("{error} {error:?}").contains("secret"),
        "the error shows the full address"
    );
    // The user must know which host is not available.
    assert!(error.to_string().contains("second.test"), "{error}");
}
