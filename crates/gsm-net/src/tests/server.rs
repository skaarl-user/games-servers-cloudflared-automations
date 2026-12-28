//! Small HTTPS servers with a test certificate.

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, LazyLock, Mutex},
};

use bytes::Bytes;
use hickory_proto::{
    op::{Message, ResponseCode},
    rr::{RData, Record, rdata::A},
};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, crypto::aws_lc_rs::default_provider},
    server::TlsStream,
};

/// The certificate authority that the test clients trust.
pub(super) static AUTHORITY: LazyLock<Authority> = LazyLock::new(Authority::new);

pub(super) struct Authority(CertifiedIssuer<'static, KeyPair>);

impl Authority {
    pub(super) fn new() -> Self {
        let mut params = CertificateParams::new([]).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let key = KeyPair::generate().unwrap();
        Self(CertifiedIssuer::self_signed(params, key).unwrap())
    }

    pub(super) fn root(&self) -> reqwest::Certificate {
        reqwest::Certificate::from_der(self.0.der()).unwrap()
    }

    /// The TLS configuration of a server with this name.
    fn server(&self, name: &str, protocol: &str) -> TlsAcceptor {
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new([name.to_owned()]).unwrap();
        let certificate = params.signed_by(&key, &self.0).unwrap();
        let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![certificate.der().clone()],
                key.serialize_der().try_into().unwrap(),
            )
            .unwrap();
        config.alpn_protocols = vec![protocol.as_bytes().to_vec()];
        TlsAcceptor::from(Arc::new(config))
    }
}

/// The list of the requests that a server received.
type Requests = Arc<Mutex<Vec<String>>>;

/// Accepts connections until the test drops the server.
struct Listener {
    address: SocketAddr,
    task: JoinHandle<()>,
}

impl Listener {
    async fn start<F>(
        tls: TlsAcceptor,
        serve: impl Fn(TlsStream<TcpStream>) -> F + Send + 'static,
    ) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                // The client stops the connection when it refuses the certificate.
                if let Ok(stream) = tls.accept(stream).await {
                    tokio::spawn(serve(stream));
                }
            }
        });
        Self { address, task }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The HTTP answer of the Quad9 server.
pub(super) struct Reply {
    pub(super) status: u16,
    pub(super) content_type: &'static str,
    pub(super) body: Vec<u8>,
}

impl From<Message> for Reply {
    fn from(message: Message) -> Self {
        Self {
            status: 200,
            content_type: "application/dns-message",
            body: message.to_vec().unwrap(),
        }
    }
}

/// An answer with these addresses.
pub(super) fn addresses(query: Message, addresses: &[Ipv4Addr]) -> Message {
    let name = query.queries[0].name().clone();
    let mut answer = query.into_response();
    for address in addresses {
        let data = RData::A(A(*address));
        answer.add_answer(Record::from_rdata(name.clone(), 60, data));
    }
    answer
}

/// An answer with a DNS response code and without an address.
pub(super) fn code(query: Message, code: ResponseCode) -> Message {
    let mut answer = query.into_response();
    answer.metadata.response_code = code;
    answer
}

/// An answer with the address of this computer.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the server needs a function of this type"
)]
pub(super) fn this_computer(query: Message) -> Option<Reply> {
    Some(addresses(query, &[Ipv4Addr::LOCALHOST]).into())
}

/// A server that replaces Quad9. It uses only HTTP/2.
pub(super) struct Quad9Server {
    pub(super) address: SocketAddr,
    names: Requests,
    _listener: Listener,
}

impl Quad9Server {
    /// Starts a server that uses this function for each query. If the result is `None`, the server does not answer.
    pub(super) async fn start(
        answer: impl Fn(Message) -> Option<Reply> + Clone + Send + 'static,
    ) -> Self {
        Self::with_tls(&AUTHORITY, "dns.quad9.net", "h2", answer).await
    }

    pub(super) async fn with_tls(
        authority: &Authority,
        name: &str,
        protocol: &str,
        answer: impl Fn(Message) -> Option<Reply> + Clone + Send + 'static,
    ) -> Self {
        let names = Requests::default();
        let log = names.clone();
        let listener = Listener::start(authority.server(name, protocol), move |stream| {
            serve_quad9(stream, log.clone(), answer.clone())
        })
        .await;
        Self {
            address: listener.address,
            names,
            _listener: listener,
        }
    }

    /// The names that the client asked for.
    pub(super) fn names(&self) -> Vec<String> {
        self.names.lock().unwrap().clone()
    }
}

async fn serve_quad9(
    stream: TlsStream<TcpStream>,
    names: Requests,
    answer: impl Fn(Message) -> Option<Reply> + Send,
) {
    let Ok(mut connection) = h2::server::handshake(stream).await else {
        names.lock().unwrap().push("not HTTP/2".to_owned());
        return;
    };
    let mut open = Vec::new();
    while let Some(Ok((mut request, mut respond))) = connection.accept().await {
        assert_eq!(request.method(), "POST");
        assert_eq!(request.uri(), "https://dns.quad9.net/dns-query");
        assert_eq!(request.headers()["content-type"], "application/dns-message");
        assert_eq!(request.headers()["accept"], "application/dns-message");
        let mut body = Vec::new();
        while let Some(part) = request.body_mut().data().await {
            body.extend_from_slice(&part.unwrap());
        }
        let query = Message::from_vec(&body).unwrap();
        names.lock().unwrap().push(query.queries[0].to_string());
        match answer(query) {
            Some(reply) => {
                let response = http::Response::builder()
                    .status(reply.status)
                    .header("content-type", reply.content_type)
                    .body(())
                    .unwrap();
                let mut body = respond.send_response(response, false).unwrap();
                body.send_data(Bytes::from(reply.body), true).unwrap();
            }
            None => open.push(respond),
        }
    }
}

/// The data that the file server sends.
pub(super) enum Output {
    /// Send this data, and close the connection.
    Close(Vec<u8>),
    /// Send this data, and then send nothing.
    Stop(Vec<u8>),
}

/// A normal HTTP answer with this body.
pub(super) fn ok(body: &[u8]) -> Output {
    let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
    Output::Close([head.as_bytes(), body].concat())
}

pub(super) fn redirect(address: &str) -> Output {
    let head = format!("HTTP/1.1 302 Found\r\nlocation: {address}\r\ncontent-length: 0\r\n\r\n");
    Output::Close(head.into_bytes())
}

/// A server for files. It uses HTTP/1.1.
pub(super) struct FileServer {
    name: String,
    address: SocketAddr,
    requests: Requests,
    _listener: Listener,
}

impl FileServer {
    /// Starts a server that uses this function for each path.
    pub(super) async fn start(
        name: &str,
        answer: impl Fn(&str) -> Output + Clone + Send + 'static,
    ) -> Self {
        Self::with_authority(&AUTHORITY, name, answer).await
    }

    pub(super) async fn with_authority(
        authority: &Authority,
        name: &str,
        answer: impl Fn(&str) -> Output + Clone + Send + 'static,
    ) -> Self {
        let requests = Requests::default();
        let log = requests.clone();
        let listener = Listener::start(authority.server(name, "http/1.1"), move |stream| {
            serve_file(stream, log.clone(), answer.clone())
        })
        .await;
        Self {
            name: name.to_owned(),
            address: listener.address,
            requests,
            _listener: listener,
        }
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("https://{}:{}{path}", self.name, self.address.port())
    }

    pub(super) fn port(&self) -> u16 {
        self.address.port()
    }

    /// The requests with their headers, in lowercase.
    pub(super) fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

async fn serve_file(
    mut stream: TlsStream<TcpStream>,
    requests: Requests,
    answer: impl Fn(&str) -> Output + Send,
) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let Ok(byte) = stream.read_u8().await else {
            return;
        };
        head.push(byte);
    }
    let head = String::from_utf8(head).unwrap().to_lowercase();
    let path = head.split(' ').nth(1).unwrap().to_owned();
    requests.lock().unwrap().push(head);
    // The client stops the connection when the data is larger than its limit. Thus, a write can fail.
    match answer(&path) {
        Output::Close(data) => {
            let _ = stream.write_all(&data).await;
            let _ = stream.shutdown().await;
        }
        Output::Stop(data) => {
            let _ = stream.write_all(&data).await;
            std::future::pending::<()>().await;
        }
    }
}
