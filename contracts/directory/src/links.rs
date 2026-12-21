//! Invite links from outside the app (owner decision D10, G78): an invite
//! link opened in a browser or mail reaches the app.
//!
//! - **The https link** people share, `https://<server>/invite/<code>`
//!   ([`crate::invites::invite_link`]), is a page the server serves
//!   ([`INVITE_PAGE_PATH`], no session): "Open in Kizuna" (the app link
//!   below), and, without the app, where to get it and the code to paste.
//! - **The app link**, `kizuna://<server>/invite/<code>` ([`app_link`]): the
//!   desktop registers its channel's scheme ([`app_scheme`]: [`APP_SCHEME`],
//!   or [`DEV_APP_SCHEME`] for Kizuna Dev, so both install side by side), so
//!   the system hands the link to the app, which opens its join screen with
//!   the code looked up. The server writes the scheme of the apps it serves
//!   (`[clients] app_scheme`). The server's host rides along, so the app can
//!   tell an invite to another server from one to its own. Only the macOS
//!   app registers a scheme for now: Linux and Windows wait for a
//!   single-instance handoff, so a link never starts a second copy.
//!
//! [`opened`] reads either kind, as the app receives it.

use crate::invites::{Parsed, display_code, parse};

/// `GET` `/invite/{code}` (no session): the invite link's page, HTML.
pub const INVITE_PAGE_PATH: &str = "/invite/{code}";

/// The URL scheme Kizuna (the prod and local builds) registers with the system.
pub const APP_SCHEME: &str = "kizuna";

/// The URL scheme Kizuna Dev registers, so the two apps never take each
/// other's links.
pub const DEV_APP_SCHEME: &str = "kizuna-dev";

/// The scheme the app of release `channel` (`"dev"`, `"prod"`, `"local"`)
/// registers and accepts.
#[must_use]
pub fn app_scheme(channel: &str) -> &'static str {
    if channel == "dev" {
        DEV_APP_SCHEME
    } else {
        APP_SCHEME
    }
}

/// The app link for `code` on the server at `host` (`chat.example.org`, or
/// `localhost:8080`), in `scheme`:
/// `kizuna://chat.example.org/invite/ABCD-EFGH-JKMN`.
#[must_use]
pub fn app_link(scheme: &str, host: &str, code: &str) -> String {
    format!("{scheme}://{host}/invite/{}", display_code(code))
}

/// Whether `host` may be written into a link: a name or address with an
/// optional port (letters, digits, `.`, `-`, `:`, `[`, `]`), at most 253
/// characters. Anything else (a `Host` header with a path, quotes or
/// spaces) is refused.
#[must_use]
pub fn host_ok(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'))
}

/// An invite link the app was asked to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedInvite {
    /// The server it was made on, lower case, with its port if it has one.
    pub host: String,
    /// The code, canonical.
    pub code: String,
}

/// Reads a link handed to the app whose scheme is `scheme` ([`app_scheme`]):
/// `<scheme>://<host>/invite/<code>` or `https://<host>/invite/<code>`
/// (`http://` too, for a server on this machine). `None` for anything else:
/// another scheme (the other channel's too), another path, or a code that
/// isn't whole.
#[must_use]
pub fn opened(url: &str, scheme: &str) -> Option<OpenedInvite> {
    let url = url.trim();
    let (theirs, rest) = url.split_once("://")?;
    let theirs = theirs.to_ascii_lowercase();
    if !(theirs == scheme || matches!(theirs.as_str(), "https" | "http")) {
        return None;
    }
    // Nothing after the path matters (a query, a fragment).
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/')?;
    // Someone's user name in front of the host is never ours to keep.
    let host = host.rsplit('@').next().unwrap_or_default();
    if !host_ok(host) {
        return None;
    }
    let code = path.strip_prefix("invite/")?.trim_end_matches('/');
    if code.contains('/') {
        return None;
    }
    match parse(code) {
        Parsed::Code(code) => Some(OpenedInvite {
            host: host.to_ascii_lowercase(),
            code,
        }),
        Parsed::Incomplete(_) | Parsed::Wrong(_) => None,
    }
}

/// The host (with its port) of a server's base URL, lower case:
/// `https://Chat.Example.org/` → `chat.example.org`. `None` if it has none.
#[must_use]
pub fn host_of(base: &str) -> Option<String> {
    let rest = base.trim().split_once("://").map_or(base, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    host_ok(host).then(|| host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invites::invite_link;

    const CODE: &str = "8XK2PQ7M4D9R";

    #[test]
    fn the_app_link_is_the_https_link_with_the_apps_scheme() {
        assert_eq!(
            app_link(APP_SCHEME, "chat.example.org", CODE),
            "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R"
        );
        let https = invite_link("https://chat.example.org", CODE);
        assert_eq!(
            https.replacen("https", APP_SCHEME, 1),
            app_link(APP_SCHEME, "chat.example.org", CODE)
        );
        assert_eq!(
            app_link(DEV_APP_SCHEME, "chat.example.org", CODE),
            "kizuna-dev://chat.example.org/invite/8XK2-PQ7M-4D9R"
        );
        assert_eq!(INVITE_PAGE_PATH.replace("{code}", "X"), "/invite/X");
    }

    #[test]
    fn both_kinds_of_link_open_the_invite() {
        let want = Some(OpenedInvite {
            host: "chat.example.org".into(),
            code: CODE.into(),
        });
        for url in [
            "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R",
            "KIZUNA://Chat.Example.org/invite/8xk2pq7m4d9r/",
            "https://chat.example.org/invite/8XK2-PQ7M-4D9R?ref=mail#top",
            " https://someone@chat.example.org/invite/8XK2-PQ7M-4D9R ",
        ] {
            assert_eq!(opened(url, APP_SCHEME), want, "{url}");
        }
        assert_eq!(
            opened("http://localhost:8080/invite/8XK2-PQ7M-4D9R", APP_SCHEME).map(|o| o.host),
            Some("localhost:8080".into())
        );
    }

    #[test]
    fn each_channel_takes_its_own_scheme_only() {
        assert_eq!(app_scheme("dev"), DEV_APP_SCHEME);
        assert_eq!(app_scheme("prod"), APP_SCHEME);
        assert_eq!(app_scheme("local"), APP_SCHEME);
        let dev = "kizuna-dev://chat.example.org/invite/8XK2-PQ7M-4D9R";
        let prod = "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R";
        assert!(opened(dev, DEV_APP_SCHEME).is_some());
        assert!(opened(prod, DEV_APP_SCHEME).is_none());
        assert!(opened(dev, APP_SCHEME).is_none());
        // The https link is everyone's.
        let https = "https://chat.example.org/invite/8XK2-PQ7M-4D9R";
        assert!(opened(https, DEV_APP_SCHEME).is_some());
    }

    #[test]
    fn anything_else_is_not_an_invite() {
        for url in [
            "",
            "8XK2-PQ7M-4D9R",
            "ftp://chat.example.org/invite/8XK2-PQ7M-4D9R",
            "kizuna://chat.example.org/join/8XK2-PQ7M-4D9R",
            "kizuna://chat.example.org/invite/8XK2-PQ7M",
            "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R/more",
            "kizuna://chat example.org/invite/8XK2-PQ7M-4D9R",
            "kizuna:///invite/8XK2-PQ7M-4D9R",
            "kizuna://chat.example.org",
        ] {
            assert_eq!(opened(url, APP_SCHEME), None, "{url}");
        }
    }

    #[test]
    fn hosts_are_checked_before_they_go_into_a_link() {
        assert!(host_ok("chat.example.org"));
        assert!(host_ok("localhost:8080"));
        assert!(host_ok("[::1]:8080"));
        for bad in ["", "a b", "a\"b", "a/b", "<x>", &"a".repeat(254)] {
            assert!(!host_ok(bad), "{bad}");
        }
        assert_eq!(
            host_of("https://Chat.Example.org/").as_deref(),
            Some("chat.example.org")
        );
        assert_eq!(
            host_of("http://localhost:8080").as_deref(),
            Some("localhost:8080")
        );
        assert_eq!(host_of("https:///x"), None);
    }
}
