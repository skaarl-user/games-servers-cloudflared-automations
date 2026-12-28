use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};

use hickory_proto::{
    op::{Message, MessageType, OpCode, Query, ResponseCode},
    rr::{Name, RData, RecordType},
};
use reqwest::{
    StatusCode,
    dns::{Addrs, Resolve, Resolving},
    header::{ACCEPT, CONTENT_TYPE},
};

use crate::{
    client::{Settings, builder},
    error::{Error, reason},
};

const QUAD9_HOST: &str = "dns.quad9.net";
const QUAD9_URL: &str = "https://dns.quad9.net/dns-query";
/// The software knows the two addresses of Quad9. Thus, it needs no other resolver to find them.
pub(crate) const QUAD9_ADDRESSES: [SocketAddr; 2] = [
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)), 443),
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(149, 112, 112, 112)), 443),
];
/// The time for one query to one address.
/// On Windows, the check of the certificate can use a maximum of 10 seconds of this time.
pub(crate) const QUERY_TIME: Duration = Duration::from_secs(12);
const DNS_MESSAGE: &str = "application/dns-message";
/// DNS permits no larger message.
const MAX_MESSAGE_BYTES: usize = 65_535;

/// The software found no address for a host name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DnsError {
    /// Quad9 is not available. The software did not use a different resolver.
    #[error(
        "Quad9 is not available. Thus, the software did not make the request. \
         Examine your internet connection. If your network blocks Quad9, you can set the value `dns` \
         of the module `network` to `system`. The cause is: {reason}"
    )]
    Quad9Unavailable {
        /// The technical cause.
        reason: String,
    },
    /// Quad9 has no address for this name.
    #[error(
        "Quad9 has no address for `{host}`. Quad9 blocked the name, or the name does not exist"
    )]
    NotFound {
        /// The name of the host.
        host: String,
    },
    /// Quad9 answered that it cannot find the address.
    #[error("Quad9 cannot find the address of `{host}`. Try again later. The cause is: {code}")]
    Quad9Failed {
        /// The name of the host.
        host: String,
        /// The DNS response code.
        code: String,
    },
    /// The resolver of the operating system gave no address.
    #[error("the operating system cannot find the address of `{host}`: {reason}")]
    SystemFailed {
        /// The name of the host.
        host: String,
        /// The technical cause.
        reason: String,
    },
    /// The name has only addresses of this computer or of the local network.
    #[error("the software does not connect to `{host}`, because its address is not public")]
    NotPublic {
        /// The name of the host.
        host: String,
    },
}

/// Finds the addresses of all hosts for the HTTP client.
#[derive(Clone)]
pub(crate) struct Resolver {
    source: Source,
    is_permitted: fn(IpAddr) -> bool,
}

#[derive(Clone)]
enum Source {
    /// One client for each address of Quad9.
    Quad9([reqwest::Client; 2]),
    System,
}

impl Resolver {
    pub(crate) fn quad9(settings: &Settings) -> Result<Self, Error> {
        // Quad9 accepts only HTTP/2.
        // Each query uses a new connection. An old connection can fail silently, for example after the
        // computer sleeps. The software would then report incorrectly that Quad9 is not available.
        let client = |address| {
            builder(settings)
                .resolve(QUAD9_HOST, address)
                .http2_prior_knowledge()
                .pool_max_idle_per_host(0)
                .timeout(settings.query_time)
                .build()
                .map_err(|error| Error::Setup(reason(error)))
        };
        let [first, second] = settings.quad9;
        Ok(Self {
            source: Source::Quad9([client(first)?, client(second)?]),
            is_permitted: settings.is_permitted,
        })
    }

    pub(crate) fn system(settings: &Settings) -> Self {
        Self {
            source: Source::System,
            is_permitted: settings.is_permitted,
        }
    }

    async fn addresses(&self, host: &str) -> Result<Vec<IpAddr>, DnsError> {
        let mut addresses = match &self.source {
            Source::Quad9(clients) => ask_quad9(clients, host).await?,
            Source::System => ask_system(host).await?,
        };
        addresses.retain(|address| (self.is_permitted)(*address));
        if addresses.is_empty() {
            return Err(DnsError::NotPublic {
                host: host.to_owned(),
            });
        }
        Ok(addresses)
    }
}

impl Resolve for Resolver {
    fn resolve(&self, name: reqwest::dns::Name) -> Resolving {
        let resolver = self.clone();
        Box::pin(async move {
            let addresses = resolver.addresses(name.as_str()).await?;
            // The HTTP client replaces port 0 with the port of the request.
            let addresses = addresses.into_iter().map(|ip| SocketAddr::new(ip, 0));
            Ok(Box::new(addresses) as Addrs)
        })
    }
}

/// Asks the first address of Quad9. If it gives no correct answer, asks the second address.
async fn ask_quad9(clients: &[reqwest::Client; 2], host: &str) -> Result<Vec<IpAddr>, DnsError> {
    let Some(query) = query(host) else {
        return Err(DnsError::NotFound {
            host: host.to_owned(),
        });
    };
    let mut failures = Vec::new();
    for client in clients {
        match exchange(client, &query).await {
            Ok(answer) => return addresses_in(&answer, host),
            Err(failure) => failures.push(failure),
        }
    }
    Err(DnsError::Quad9Unavailable {
        reason: failures.join("; "),
    })
}

/// The query for the IPv4 addresses of a host, or nothing if DNS does not permit the name.
///
/// The software connects to Quad9 through IPv4. Thus, a query for IPv6 addresses is not necessary.
fn query(host: &str) -> Option<Query> {
    let mut name = Name::from_ascii(host).ok()?;
    name.set_fqdn(true);
    Some(Query::query(name, RecordType::A))
}

/// Sends one query and reads the answer, as RFC 8484 specifies.
async fn exchange(client: &reqwest::Client, query: &Query) -> Result<Message, String> {
    let mut message = Message::new(0, MessageType::Query, OpCode::Query);
    message.metadata.recursion_desired = true;
    message.add_query(query.clone());
    let request = client
        .post(QUAD9_URL)
        .header(CONTENT_TYPE, DNS_MESSAGE)
        .header(ACCEPT, DNS_MESSAGE)
        .body(message.to_vec().map_err(|error| error.to_string())?);

    let mut response = request.send().await.map_err(reason)?;
    if response.status() != StatusCode::OK {
        return Err(format!("the HTTP status is {}", response.status()));
    }
    let content_type = response.headers().get(CONTENT_TYPE);
    if content_type.is_none_or(|value| value != DNS_MESSAGE) {
        return Err("the answer is not a DNS message".to_owned());
    }
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.map_err(reason)? {
        if body.len() + part.len() > MAX_MESSAGE_BYTES {
            return Err("the answer is too large".to_owned());
        }
        body.extend_from_slice(&part);
    }
    read_answer(&body, query)
}

/// Reads a DNS message, and examines if it is a full answer to the query.
fn read_answer(body: &[u8], query: &Query) -> Result<Message, String> {
    let answer = Message::from_vec(body).map_err(|error| error.to_string())?;
    if answer.metadata.id == 0
        && answer.metadata.message_type == MessageType::Response
        && answer.metadata.op_code == OpCode::Query
        && !answer.metadata.truncation
        && answer.queries == [query.clone()]
    {
        Ok(answer)
    } else {
        Err("the answer does not agree with the query".to_owned())
    }
}

fn addresses_in(answer: &Message, host: &str) -> Result<Vec<IpAddr>, DnsError> {
    let host = host.to_owned();
    let code = answer.metadata.response_code;
    if !matches!(code, ResponseCode::NoError | ResponseCode::NXDomain) {
        return Err(DnsError::Quad9Failed {
            host,
            code: code.to_string(),
        });
    }
    let addresses: Vec<_> = answer
        .answers
        .iter()
        .filter_map(|record| match &record.data {
            RData::A(address) => Some(IpAddr::V4(address.0)),
            _ => None,
        })
        .collect();
    if addresses.is_empty() {
        return Err(DnsError::NotFound { host });
    }
    Ok(addresses)
}

async fn ask_system(host: &str) -> Result<Vec<IpAddr>, DnsError> {
    match tokio::net::lookup_host((host, 0)).await {
        Ok(addresses) => Ok(addresses.map(|address| address.ip()).collect()),
        Err(error) => Err(DnsError::SystemFailed {
            host: host.to_owned(),
            reason: error.to_string(),
        }),
    }
}

/// Examines if an address is public.
///
/// A hostile name must not send our requests to this computer or to a device in the local network.
pub(crate) fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [first, second, ..] = address.octets();
    // 0.0.0.0/8 is "this network". 100.64.0.0/10 is the internal network of an internet provider.
    let is_internal = first == 0 || (first == 100 && (64..128).contains(&second));
    !(is_internal
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_multicast()
        || address.is_broadcast())
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    match address.segments() {
        // An IPv4 address, from an IPv4 connection (`::ffff:0:0/96`) or from NAT64 (`64:ff9b::/96`).
        [0, 0, 0, 0, 0, 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
            is_public_v4(Ipv4Addr::from(u32::from(high) << 16 | u32::from(low)))
        }
        // All other public addresses are in `2000::/3`.
        [first, ..] => first & 0xe000 == 0x2000,
    }
}

#[cfg(test)]
mod tests {
    use hickory_proto::rr::{Record, rdata::A};

    use super::*;

    fn answer(query: &Query) -> Message {
        let mut answer = Message::new(0, MessageType::Response, OpCode::Query);
        answer.add_query(query.clone());
        let address = RData::A(A(Ipv4Addr::new(9, 9, 9, 9)));
        answer.add_answer(Record::from_rdata(query.name().clone(), 60, address));
        answer
    }

    #[test]
    fn a_query_contains_the_full_name() {
        for host in ["github.com", "github.com.", "GitHub.com"] {
            let query = query(host).unwrap();
            assert!(query.to_string().eq_ignore_ascii_case("github.com. IN A"));
        }
        for host in ["a..b", &"a".repeat(64), &"a.".repeat(128)] {
            assert!(query(host).is_none(), "{host}");
        }
    }

    #[test]
    fn only_a_full_answer_to_the_query_is_correct() {
        let query = query("github.com").unwrap();
        let correct = answer(&query);
        assert!(read_answer(&correct.to_vec().unwrap(), &query).is_ok());

        let changes: [fn(&mut Message); 6] = [
            |answer| answer.metadata.id = 1,
            |answer| answer.metadata.message_type = MessageType::Query,
            |answer| answer.metadata.op_code = OpCode::Update,
            |answer| answer.metadata.truncation = true,
            |answer| answer.queries.clear(),
            |answer| answer.queries[0] = super::query("example.com").unwrap(),
        ];
        for (number, change) in changes.into_iter().enumerate() {
            let mut answer = correct.clone();
            change(&mut answer);
            let body = answer.to_vec().unwrap();
            assert!(read_answer(&body, &query).is_err(), "{number}");
        }
        assert!(read_answer(b"", &query).is_err());
        assert!(read_answer(&correct.to_vec().unwrap()[..20], &query).is_err());
    }

    #[test]
    fn a_local_address_is_not_public() {
        for address in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "127.255.255.255",
            "169.254.169.254",
            "172.16.0.1",
            "192.168.1.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.1.1",
            "64:ff9b::10.0.0.1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in [
            "1.0.0.0",
            "9.9.9.9",
            "100.63.255.255",
            "100.128.0.1",
            "140.82.121.4",
            "172.32.0.1",
            "2620:fe::fe",
            "::ffff:9.9.9.9",
            "64:ff9b::9.9.9.9",
        ] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }
}
