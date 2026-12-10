//! Web addresses the app takes from outside, checked before use: a server typed into the
//! picker, and the links a server sends that open in the browser (the release page, the
//! identity server's sign-in page). Only `https`; `http` to this computer too, but only in a
//! development build (the server it talks to is on this computer itself). Never `file:`,
//! `smb:`, `search-ms:` or a UNC path (`\\host\share`), which the OS would open as
//! something other than a web page.
//!
//! Parsed by hand, narrower than RFC 3986: printable ASCII only, a scheme matched without
//! regard to case, no user name or password before the host, a host of letters, digits, dots
//! and dashes (compared in lower case) or an IP address (IPv6 in brackets), and an optional
//! port.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use gpui::App;

/// A web address that passed the check ([`WebAddress::parse`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAddress {
    /// `https` (else `http`).
    secure: bool,
    /// In lower case; an IPv6 address in its brackets.
    host: String,
    port: Option<u16>,
    /// The path, query and fragment, as given (`""` or starting with `/`, `?` or `#`).
    rest: String,
}

impl WebAddress {
    /// `text` as a web address for a build talking to `server`: `https://` anywhere;
    /// `http://` to this computer only when `server` is on this computer too
    /// ([`is_local_server`]). `None` for anything else, or a malformed one.
    #[must_use]
    pub fn parse(text: &str, server: Option<&str>) -> Option<Self> {
        let address = Self::parse_any(text)?;
        (address.secure || (address.is_local() && is_local_server(server))).then_some(address)
    }

    /// `text` as an `http(s)` address, wherever its host is (not yet allowed or refused).
    #[must_use]
    pub fn parse_any(text: &str) -> Option<Self> {
        if text.is_empty() || !text.bytes().all(allowed_byte) {
            return None;
        }
        let (scheme, after) = text.split_once("://")?;
        let secure = if scheme.eq_ignore_ascii_case("https") {
            true
        } else if scheme.eq_ignore_ascii_case("http") {
            false
        } else {
            return None;
        };
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        let (authority, rest) = after.split_at(end);
        // A user name or password before the host (`https://good.example@evil.example`).
        if authority.contains('@') {
            return None;
        }
        let (host, port) = split_host(authority)?;
        Some(Self {
            secure,
            host,
            port,
            rest: rest.to_owned(),
        })
    }

    /// The host, in lower case (an IPv6 address in brackets).
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The path, query and fragment, as given.
    #[must_use]
    pub fn rest(&self) -> &str {
        &self.rest
    }

    /// `localhost`, or a loopback address (`127.0.0.0/8`, `::1`).
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.host == "localhost" || self.ip().is_some_and(|ip| ip.is_loopback())
    }

    /// The host as an IP address, if it is one.
    #[must_use]
    pub fn ip(&self) -> Option<IpAddr> {
        match self.host.strip_prefix('[') {
            Some(v6) => v6
                .strip_suffix(']')
                .and_then(|v6| v6.parse::<Ipv6Addr>().ok())
                .map(IpAddr::V6),
            None => self.host.parse::<Ipv4Addr>().ok().map(IpAddr::V4),
        }
    }
}

/// `scheme://host[:port]rest`, the scheme and host in lower case.
impl fmt::Display for WebAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = if self.secure { "https" } else { "http" };
        write!(f, "{scheme}://{}", self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        f.write_str(&self.rest)
    }
}

/// Printable ASCII that may appear in an address as typed or sent: no spaces, controls or
/// letters outside ASCII, and none of the characters RFC 3986 never allows (a backslash
/// above all: Windows reads it as `/`).
const fn allowed_byte(b: u8) -> bool {
    b.is_ascii_graphic()
        && !matches!(
            b,
            b'\\' | b'"' | b'<' | b'>' | b'^' | b'`' | b'{' | b'|' | b'}'
        )
}

/// `host[:port]` or `[v6][:port]`: the host in lower case, and the port.
fn split_host(authority: &str) -> Option<(String, Option<u16>)> {
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (inside, after) = v6.split_once(']')?;
        inside.parse::<Ipv6Addr>().ok()?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (format!("[{}]", inside.to_ascii_lowercase()), port)
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        (host.to_ascii_lowercase(), port)
    };
    if !host.starts_with('[') && !is_host_name(&host) {
        return None;
    }
    let port = match port {
        None => None,
        Some(digits) => Some(port_number(digits)?),
    };
    Some((host, port))
}

/// A name (`chat.example.org`, `localhost`) or an IPv4 address, in lower case: labels of
/// letters, digits and inner dashes; one ending in digits only must be a whole IPv4 address.
fn is_host_name(host: &str) -> bool {
    let labels_ok = !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    let numeric_end = host
        .rsplit('.')
        .next()
        .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()));
    labels_ok && (!numeric_end || host.parse::<Ipv4Addr>().is_ok())
}

/// A port: 1–65535, digits only.
fn port_number(digits: &str) -> Option<u16> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u16>().ok().filter(|port| *port != 0)
}

/// Whether `server` (the address this build talks to) is on this computer: a development
/// build, where `http://` to this computer is allowed too.
#[must_use]
pub fn is_local_server(server: Option<&str>) -> bool {
    server
        .and_then(WebAddress::parse_any)
        .is_some_and(|server| server.is_local())
}

/// Opens `url` in the system browser if it passes the check for a build talking to `server`
/// ([`WebAddress::parse`]); else logs that it was refused (never what it was: a link can
/// carry a secret) and opens nothing. The address that opened, if it did.
pub fn open_in_browser(url: &str, server: Option<&str>, cx: &App) -> Option<WebAddress> {
    let Some(address) = WebAddress::parse(url, server) else {
        log::warn!("refused to open a link that isn't https");
        return None;
    };
    open(&address, cx);
    Some(address)
}

/// Opens `address` (checked already) in the system browser.
pub fn open(address: &WebAddress, cx: &App) {
    cx.open_url(&address.to_string());
}

#[cfg(test)]
mod tests;
