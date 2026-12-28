use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};

use bytes::Bytes;
use gsm_core::config::Dns;
use reqwest::{StatusCode, Url, header::LOCATION, redirect};

use crate::{
    dns::{DnsError, QUAD9_ADDRESSES, QUERY_TIME, Resolver, is_public},
    error::{Error, UrlError, causes, reason},
};

const MAX_REDIRECTS: usize = 5;

/// The HTTP client of the software. A copy uses the same connections.
#[derive(Debug, Clone)]
pub struct HttpClient {
    http: reqwest::Client,
    fetch_time: Duration,
    pub(crate) download_time: Duration,
}

impl HttpClient {
    /// Makes a client that uses this resolver for all requests.
    ///
    /// To change the resolver, make a new client.
    ///
    /// # Errors
    ///
    /// The computer cannot make secure connections.
    pub fn new(dns: Dns) -> Result<Self, Error> {
        Self::with_settings(dns, &Settings::PRODUCT)
    }

    pub(crate) fn with_settings(dns: Dns, settings: &Settings) -> Result<Self, Error> {
        let resolver = match dns {
            Dns::Quad9 => Resolver::quad9(settings)?,
            Dns::System => Resolver::system(settings),
        };
        let http = builder(settings)
            .dns_resolver(Arc::new(resolver))
            .connect_timeout(settings.connect_time)
            .read_timeout(settings.idle_time)
            .build()
            .map_err(|error| Error::Setup(reason(error)))?;
        Ok(Self {
            http,
            fetch_time: settings.fetch_time,
            download_time: settings.download_time,
        })
    }

    /// Reads a small quantity of data into the memory, for example a version list.
    ///
    /// This function does not verify the data.
    /// If the publisher supplies a checksum, use [`Checksum::verify`](crate::Checksum::verify) before you use the data.
    ///
    /// # Errors
    ///
    /// The request failed, or the data is larger than `max_bytes`.
    pub async fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, Error> {
        let mut body = self.open(url, max_bytes, self.fetch_time).await?;
        let mut data = Vec::new();
        while let Some(part) = body.next().await? {
            data.extend_from_slice(&part);
        }
        Ok(data)
    }

    /// Sends the request and follows the redirects. The time limit includes the time to read the body.
    ///
    /// This function follows the redirects itself. Thus, each error contains the host that caused it.
    pub(crate) async fn open(
        &self,
        url: &str,
        max_bytes: u64,
        time: Duration,
    ) -> Result<Body, Error> {
        let end = Instant::now() + time;
        let mut url = Url::parse(url).map_err(|error| UrlError::Invalid(error.to_string()))?;
        for _ in 0..=MAX_REDIRECTS {
            examine(&url)?;
            let host = host_of(&url);
            let response = self
                .http
                .get(url.clone())
                .timeout(end.saturating_duration_since(Instant::now()))
                .send()
                .await
                .map_err(|error| request_error(error, &host))?;
            if let Some(next) = redirect_of(&response, &url)? {
                url = next;
            } else {
                return Body::new(response, host, max_bytes);
            }
        }
        Err(UrlError::TooManyRedirects(host_of(&url)).into())
    }
}

/// The body of a response. It never supplies more than the permitted number of bytes.
pub(crate) struct Body {
    response: reqwest::Response,
    pub(crate) host: String,
    /// The size that the host reported.
    pub(crate) total: Option<u64>,
    pub(crate) received: u64,
    max_bytes: u64,
}

impl Body {
    fn new(response: reqwest::Response, host: String, max_bytes: u64) -> Result<Self, Error> {
        if response.status() != StatusCode::OK {
            return Err(Error::Status {
                host,
                status: response.status().as_u16(),
            });
        }
        let total = response.content_length();
        if total.is_some_and(|total| total > max_bytes) {
            return Err(Error::TooLarge { host, max_bytes });
        }
        Ok(Self {
            response,
            host,
            total,
            received: 0,
            max_bytes,
        })
    }

    pub(crate) async fn next(&mut self) -> Result<Option<Bytes>, Error> {
        let part = self
            .response
            .chunk()
            .await
            .map_err(|error| request_error(error, &self.host))?;
        if let Some(part) = &part {
            self.received = self.received.saturating_add(part.len() as u64);
            if self.received > self.max_bytes {
                return Err(Error::TooLarge {
                    host: self.host.clone(),
                    max_bytes: self.max_bytes,
                });
            }
        }
        Ok(part)
    }
}

/// The values that the tests replace. The public interface does not supply them,
/// because a different value can make the requests less secure.
pub(crate) struct Settings {
    pub(crate) quad9: [SocketAddr; 2],
    pub(crate) is_permitted: fn(IpAddr) -> bool,
    pub(crate) query_time: Duration,
    /// The time to find the address and to connect. It includes the queries to the two addresses of Quad9.
    pub(crate) connect_time: Duration,
    /// The maximum time without new data. It must be longer than `connect_time`, because it starts at the same time.
    pub(crate) idle_time: Duration,
    pub(crate) fetch_time: Duration,
    pub(crate) download_time: Duration,
    /// Selects the root certificates. The product uses the ones of the operating system.
    pub(crate) with_roots: fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder,
}

impl Settings {
    pub(crate) const PRODUCT: Self = Self {
        quad9: QUAD9_ADDRESSES,
        is_permitted: is_public,
        query_time: QUERY_TIME,
        connect_time: Duration::from_secs(45),
        idle_time: Duration::from_mins(1),
        fetch_time: Duration::from_mins(2),
        download_time: Duration::from_hours(2),
        with_roots: |builder| builder,
    };
}

/// The rules for all connections, also for the connections to Quad9.
pub(crate) fn builder(settings: &Settings) -> reqwest::ClientBuilder {
    // A proxy could find the addresses itself. The user agent has no version, because the host does not need it.
    (settings.with_roots)(reqwest::Client::builder())
        .https_only(true)
        .no_proxy()
        .redirect(redirect::Policy::none())
        .user_agent("gsm")
}

/// Permits only HTTPS and host names. An IP address would not use the resolver.
fn examine(url: &Url) -> Result<(), UrlError> {
    if url.scheme() != "https" {
        Err(UrlError::NotHttps(host_of(url)))
    } else if url.domain().is_none() {
        Err(UrlError::NotAName(host_of(url)))
    } else {
        Ok(())
    }
}

/// The address of the next request, if the response is a redirect.
fn redirect_of(response: &reqwest::Response, url: &Url) -> Result<Option<Url>, UrlError> {
    let location = response.headers().get(LOCATION);
    let Some(location) = location.filter(|_| response.status().is_redirection()) else {
        return Ok(None);
    };
    location
        .to_str()
        .ok()
        .and_then(|location| url.join(location).ok())
        .map(Some)
        .ok_or_else(|| UrlError::Invalid(format!("the redirect of `{}`", host_of(url))))
}

fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_owned()
}

fn request_error(error: reqwest::Error, host: &str) -> Error {
    let dns_error = causes(&error).find_map(|cause| cause.downcast_ref::<DnsError>());
    if let Some(error) = dns_error {
        return error.clone().into();
    }
    let host = host.to_owned();
    if error.is_timeout() {
        Error::Timeout { host }
    } else {
        Error::Connection {
            host,
            reason: reason(error),
        }
    }
}
