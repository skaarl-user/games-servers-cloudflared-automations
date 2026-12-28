//! Tests of the full client with local servers. They use the same functions as the product.
//! Only the values of `Settings` are different.

mod dns;
mod downloads;
mod requests;
mod server;

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

use gsm_core::config::Dns;

use crate::{
    HttpClient,
    client::Settings,
    tests::server::{AUTHORITY, Quad9Server},
};

/// A client that uses these two addresses for Quad9, and that trusts the test servers.
fn client(quad9: [SocketAddr; 2]) -> HttpClient {
    HttpClient::with_settings(Dns::Quad9, &settings(quad9)).unwrap()
}

fn settings(quad9: [SocketAddr; 2]) -> Settings {
    Settings {
        quad9,
        // The test servers operate on this computer.
        is_permitted: |_| true,
        with_roots: |builder| builder.tls_certs_only([AUTHORITY.root()]),
        ..Settings::PRODUCT
    }
}

/// A client with a Quad9 server that sends all names to this computer.
async fn normal_client() -> (Quad9Server, HttpClient) {
    let quad9 = Quad9Server::start(server::this_computer).await;
    let client = client([quad9.address; 2]);
    (quad9, client)
}

/// The server received no request, or the directory contains no file.
const NONE: [&str; 0] = [];
/// A limit for tests of a server that does not answer.
const SHORT: Duration = Duration::from_millis(300);
/// No server listens at these addresses.
const CLOSED: [SocketAddr; 2] = [
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 1),
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 2),
];
