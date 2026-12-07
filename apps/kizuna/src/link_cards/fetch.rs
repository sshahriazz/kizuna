//! The link fetcher (slice 11.3): an outside page's head, fetched through
//! its own HTTP client so nothing else shares its rules.
//!
//! - **Addresses:** every name is resolved by [`Guarded`], which keeps
//!   only public addresses ([`super::guard::public`]) and refuses the
//!   name if none is left; reqwest then connects only to those, so a name
//!   that changes its answer between check and connect (DNS rebinding)
//!   gains nothing. An address written in the link is checked the same.
//! - **Links:** `http` or `https` only, on their default ports, without
//!   a user or password in them.
//! - **Redirects** are followed here, at most [`REDIRECTS_MAX`], each hop
//!   checked as the first.
//! - **Caps:** [`TIMEOUT`] a request (connect: [`CONNECT_TIMEOUT`]),
//!   [`BYTES_MAX`] of body (reading stops at the head's end), HTML only.
//! - **Nothing of ours goes out:** no cookies (reqwest keeps none unless
//!   asked), no proxy from the environment, a plain user agent.
//!
//! Links are message content: they are never logged.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use reqwest::{Client, StatusCode, Url};

use super::guard;

/// The most redirects followed.
pub const REDIRECTS_MAX: usize = 3;
/// One request, whole.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Connecting.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// The most body read.
pub const BYTES_MAX: usize = 512 * 1024;
/// What the fetcher calls itself.
const USER_AGENT: &str = "Mozilla/5.0 (compatible; KizunaLinkCards/1.0)";

/// Why a page wasn't fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not an `http`/`https` link, a user or password in it, or no host.
    Link,
    /// A port other than the scheme's own.
    Port,
    /// No public address: private, loopback, link-local, metadata, ….
    Address,
    /// More than [`REDIRECTS_MAX`] redirects.
    Redirects,
    /// Not a success.
    Status(u16),
    /// Not HTML.
    NotHtml,
    /// Couldn't connect, timed out, or the connection broke.
    Network,
}

/// Resolution that keeps only public addresses (or loopback too, in
/// tests).
#[derive(Debug, Clone, Copy)]
struct Guarded {
    loopback: bool,
}

/// A name with no public address.
#[derive(Debug)]
struct Blocked;

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no public address")
    }
}

impl std::error::Error for Blocked {}

impl Guarded {
    fn allows(self, ip: IpAddr) -> bool {
        guard::public(ip) || (self.loopback && ip.is_loopback())
    }
}

impl Resolve for Guarded {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let me = *self;
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|a| me.allows(a.ip()))
                .collect();
            if found.is_empty() {
                return Err(Box::new(Blocked) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// A fetched page: where it ended up, and its start (lossy UTF-8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub url: Url,
    pub html: String,
}

/// The fetcher.
#[derive(Debug, Clone)]
pub struct Fetcher {
    client: Client,
    guard: Guarded,
    /// Any port (tests' local servers).
    any_port: bool,
}

impl Fetcher {
    /// The fetcher with its rules.
    ///
    /// # Errors
    /// The HTTP client couldn't be built (TLS setup).
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with(Guarded { loopback: false }, false)
    }

    /// One that also reaches loopback, on any port: tests' local servers
    /// only (everything else still refused).
    #[cfg(test)]
    pub(crate) fn for_local_tests() -> Self {
        Self::with(Guarded { loopback: true }, true).expect("a client")
    }

    fn with(guard: Guarded, any_port: bool) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .dns_resolver(Arc::new(guard))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent(USER_AGENT)
            .pool_max_idle_per_host(0)
            .build()?;
        Ok(Self {
            client,
            guard,
            any_port,
        })
    }

    /// Whether `url` may be fetched, before any connection.
    fn check(&self, url: &Url) -> Result<(), Refused> {
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Refused::Link);
        }
        let host = url.host_str().ok_or(Refused::Link)?;
        let default = match url.scheme() {
            "https" => 443,
            _ => 80,
        };
        if !self.any_port && url.port_or_known_default() != Some(default) {
            return Err(Refused::Port);
        }
        // An address written in the link never reaches the resolver.
        let literal = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = literal.parse::<IpAddr>()
            && !self.guard.allows(ip)
        {
            return Err(Refused::Address);
        }
        Ok(())
    }

    /// `link`'s page, following up to [`REDIRECTS_MAX`] redirects.
    ///
    /// # Errors
    /// Why it wasn't fetched ([`Refused`]).
    pub async fn page(&self, link: &str) -> Result<Page, Refused> {
        let mut url = Url::parse(link).map_err(|_| Refused::Link)?;
        for _ in 0..=REDIRECTS_MAX {
            self.check(&url)?;
            let mut response = self
                .client
                .get(url.clone())
                .header(ACCEPT, "text/html,application/xhtml+xml")
                .send()
                .await
                .map_err(|e| refused(&e))?;
            let status = response.status();
            if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
                let to = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|l| l.to_str().ok())
                    .ok_or(Refused::Status(status.as_u16()))?;
                url = url.join(to).map_err(|_| Refused::Link)?;
                continue;
            }
            if !status.is_success() {
                return Err(Refused::Status(status.as_u16()));
            }
            let html = response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|t| t.to_str().ok())
                .is_some_and(|t| {
                    let t = t.trim_start().to_ascii_lowercase();
                    t.starts_with("text/html") || t.starts_with("application/xhtml+xml")
                });
            if !html {
                return Err(Refused::NotHtml);
            }
            let mut body: Vec<u8> = Vec::new();
            while body.len() < BYTES_MAX {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        let room = BYTES_MAX - body.len();
                        body.extend_from_slice(&chunk[..chunk.len().min(room)]);
                        if ends_head(&body) {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => return Err(refused(&e)),
                }
            }
            return Ok(Page {
                url,
                html: String::from_utf8_lossy(&body).into_owned(),
            });
        }
        Err(Refused::Redirects)
    }
}

/// Whether `body` holds the end of the head (`</head` or `<body`, any
/// case): no need to read on.
fn ends_head(body: &[u8]) -> bool {
    body.windows(6)
        .any(|w| w.eq_ignore_ascii_case(b"</head") || w[..5].eq_ignore_ascii_case(b"<body"))
}

/// A request's failure: a name with no public address is `Address`.
fn refused(e: &reqwest::Error) -> Refused {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(s) = source {
        if s.is::<Blocked>() {
            return Refused::Address;
        }
        source = s.source();
    }
    Refused::Network
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
