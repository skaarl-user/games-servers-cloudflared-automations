//! The client asks only Quad9, and it never changes to a different resolver.

use std::net::Ipv4Addr;

use gsm_core::config::Dns;
use hickory_proto::op::{Message, ResponseCode};

use super::{
    CLOSED, NONE, SHORT, client, normal_client,
    server::{
        AUTHORITY, Authority, FileServer, Quad9Server, Reply, addresses, code, ok, redirect,
        this_computer,
    },
    settings,
};
use crate::{DnsError, Error, HttpClient, client::Settings};

/// Makes a request to `localhost`. The operating system knows this name, but a test server does not.
/// Thus, the file server gets a request if the client uses the operating system.
async fn error_of(client: &HttpClient) -> DnsError {
    let files = FileServer::start("localhost", |_| ok(b"data")).await;
    let error = client.fetch(&files.url("/"), 100).await.unwrap_err();
    assert_eq!(files.requests(), NONE);
    match error {
        Error::Dns(error) => error,
        error => panic!("{error:?}"),
    }
}

fn is_unavailable(error: &DnsError) -> bool {
    matches!(error, DnsError::Quad9Unavailable { .. })
}

#[tokio::test]
async fn quad9_gets_a_query_for_each_name() {
    let (quad9, client) = normal_client().await;
    let second = FileServer::start("second.test", |_| ok(b"data")).await;
    let address = second.url("/");
    let first = FileServer::start("localhost", move |_| redirect(&address)).await;

    assert_eq!(client.fetch(&first.url("/"), 100).await.unwrap(), b"data");
    assert_eq!(quad9.names(), ["localhost. IN A", "second.test. IN A"]);
}

#[tokio::test]
async fn the_second_address_replaces_the_first() {
    let quad9 = Quad9Server::start(this_computer).await;
    let files = FileServer::start("files.test", |_| ok(b"data")).await;
    let silent = Quad9Server::start(|_| None).await;
    let incorrect = Quad9Server::start(|query| {
        Some(Reply {
            status: 503,
            ..addresses(query, &[Ipv4Addr::LOCALHOST]).into()
        })
    })
    .await;

    for first in [CLOSED[0], silent.address, incorrect.address] {
        let settings = Settings {
            query_time: SHORT,
            ..settings([first, quad9.address])
        };
        let client = HttpClient::with_settings(Dns::Quad9, &settings).unwrap();
        assert_eq!(client.fetch(&files.url("/"), 100).await.unwrap(), b"data");
    }
    assert_eq!(quad9.names().len(), 3);
}

#[tokio::test]
async fn without_quad9_there_is_no_request() {
    let error = error_of(&client(CLOSED)).await;
    assert!(is_unavailable(&error), "{error:?}");
    // The message names the setting that the user can change.
    assert!(error.to_string().contains("`dns`"), "{error}");
}

#[tokio::test]
async fn a_silent_quad9_stops_the_request() {
    let silent = Quad9Server::start(|_| None).await;
    let settings = Settings {
        query_time: SHORT,
        ..settings([silent.address; 2])
    };
    let client = HttpClient::with_settings(Dns::Quad9, &settings).unwrap();
    assert!(is_unavailable(&error_of(&client).await));
    assert_eq!(silent.names().len(), 2);
}

#[tokio::test]
async fn a_false_quad9_server_gets_no_query() {
    let other = Authority::new();
    for (authority, name, protocol) in [
        (&other, "dns.quad9.net", "h2"),
        (&*AUTHORITY, "files.test", "h2"),
        // Quad9 does not support HTTP/1.1.
        (&*AUTHORITY, "dns.quad9.net", "http/1.1"),
    ] {
        let server = Quad9Server::with_tls(authority, name, protocol, this_computer).await;
        let error = error_of(&client([server.address; 2])).await;
        assert!(is_unavailable(&error), "{name} {protocol}: {error:?}");
        assert_eq!(server.names(), NONE);
    }
}

#[tokio::test]
async fn an_incorrect_answer_is_not_an_answer() {
    fn correct(query: Message) -> Reply {
        addresses(query, &[Ipv4Addr::LOCALHOST]).into()
    }
    let answers: [fn(Message) -> Reply; 5] = [
        |query| Reply {
            status: 500,
            ..correct(query)
        },
        // A redirect must not send the query to a different server.
        |query| Reply {
            status: 302,
            ..correct(query)
        },
        |query| Reply {
            content_type: "text/html",
            ..correct(query)
        },
        // Without the size limit, this answer is correct.
        |query| {
            let mut reply = correct(query);
            reply.body.resize(65_536, 0);
            reply
        },
        |query| Reply {
            body: b"<html>".to_vec(),
            ..correct(query)
        },
    ];
    for (number, answer) in answers.into_iter().enumerate() {
        let quad9 = Quad9Server::start(move |query| Some(answer(query))).await;
        let error = error_of(&client([quad9.address; 2])).await;
        assert!(is_unavailable(&error), "{number}: {error:?}");
        assert_eq!(quad9.names().len(), 2, "{number}");
    }
}

#[tokio::test]
async fn a_blocked_name_stops_the_request() {
    for answer in [
        |query| Some(code(query, ResponseCode::NXDomain).into()),
        |query| Some(code(query, ResponseCode::NoError).into()),
    ] {
        let quad9 = Quad9Server::start(answer).await;
        let error = error_of(&client([quad9.address; 2])).await;
        assert_eq!(
            error,
            DnsError::NotFound {
                host: "localhost".to_owned()
            }
        );
        // The first answer is correct. Thus, there is no second query.
        assert_eq!(quad9.names().len(), 1);
    }
}

#[tokio::test]
async fn a_failure_of_quad9_stops_the_request() {
    let quad9 = Quad9Server::start(|query| Some(code(query, ResponseCode::ServFail).into())).await;
    let error = error_of(&client([quad9.address; 2])).await;
    assert!(matches!(error, DnsError::Quad9Failed { .. }), "{error:?}");
}

#[tokio::test]
async fn a_name_cannot_lead_to_this_computer() {
    let quad9 = Quad9Server::start(this_computer).await;
    let settings = Settings {
        is_permitted: Settings::PRODUCT.is_permitted,
        ..settings([quad9.address; 2])
    };
    for dns in [Dns::Quad9, Dns::System] {
        let client = HttpClient::with_settings(dns, &settings).unwrap();
        let error = error_of(&client).await;
        assert!(matches!(error, DnsError::NotPublic { .. }), "{error:?}");
    }
}

#[tokio::test]
async fn the_user_can_select_the_operating_system() {
    let quad9 = Quad9Server::start(this_computer).await;
    let files = FileServer::start("localhost", |_| ok(b"data")).await;
    let client = HttpClient::with_settings(Dns::System, &settings([quad9.address; 2])).unwrap();
    assert_eq!(client.fetch(&files.url("/"), 100).await.unwrap(), b"data");
    assert_eq!(quad9.names(), NONE);
}
