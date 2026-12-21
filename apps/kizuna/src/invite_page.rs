//! `GET /invite/{code}` (owner decision D10, G78; contract:
//! `kizuna_contract_directory::links`): the page an invite link opens in a
//! browser. No session, and nothing read from the database (the app looks
//! the invite up itself, through `directory.preview_invite`), so there is
//! nothing here to limit.
//!
//! - **Open in Kizuna:** the app link, `kizuna://<host>/invite/<code>` (the
//!   scheme is `[clients] app_scheme`: `kizuna-dev` on the dev server, for
//!   Kizuna Dev), which the macOS app registers: the system hands it to the
//!   app, and its join screen opens with the invite looked up. `<host>` is
//!   the request's `Host` (an HTTP/2 request's `:authority` when it has
//!   none), checked to be only a name and a port first; without a usable one
//!   the page offers the code alone.
//! - Never indexed (`X-Robots-Tag: noindex`, as every page of
//!   [`crate::html_page`]): a code is in the address.
//! - **Without the app:** where to get it (`[clients] release_url`), then
//!   Join with an invite and the code to type.
//! - A code that isn't whole answers 404 with a page saying so.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::Response;
use axum::routing::get;
use kizuna_contract_directory::invites::{Parsed, display_code, parse};
use kizuna_contract_directory::links::{INVITE_PAGE_PATH, app_link, host_ok};

use crate::html_page::{Allows, escape, page};

/// The page's title.
pub const TITLE: &str = "You're invited to Kizuna";
/// A code that doesn't read as one.
pub const BROKEN_TITLE: &str = "This invite link doesn't work";

#[derive(Clone)]
struct InvitePage {
    /// Where people get the app (`[clients] release_url`, https).
    release_url: String,
    /// The scheme the apps register (`[clients] app_scheme`).
    app_scheme: String,
}

/// The invite link's page; `app_scheme` is the apps' (`[clients] app_scheme`).
pub fn router(release_url: String, app_scheme: String) -> Router {
    Router::new()
        .route(INVITE_PAGE_PATH, get(show))
        .with_state(InvitePage {
            release_url,
            app_scheme,
        })
}

async fn show(
    State(state): State<InvitePage>,
    headers: HeaderMap,
    uri: Uri,
    Path(code): Path<String>,
) -> Response {
    let Parsed::Code(code) = parse(&code) else {
        return page(
            StatusCode::NOT_FOUND,
            BROKEN_TITLE,
            "<p>Check the link, or ask the person who sent it for a new one.</p>",
            Allows::Nothing,
        );
    };
    // HTTP/1.1 sends `Host`; HTTP/2 may send only `:authority`, which is the
    // request's URI's.
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()))
        .filter(|h| host_ok(h));
    page(
        StatusCode::OK,
        TITLE,
        &body(&code, host, &state),
        Allows::Nothing,
    )
}

/// The page's words: Open in Kizuna (with a usable `host`), then the way in
/// without the app.
fn body(code: &str, host: Option<&str>, state: &InvitePage) -> String {
    let shown = display_code(code);
    let open = host.map_or_else(String::new, |host| {
        format!(
            "<p>Someone invited you to a workspace on {host}.</p>\
             <p><a href=\"{link}\" style=\"display: inline-block; font-size: 1rem; \
             padding: .6rem 1.2rem; border-radius: .5rem; background: #1f2937; color: #fff; \
             text-decoration: none\">Open in Kizuna</a></p>",
            host = escape(host),
            link = escape(&app_link(&state.app_scheme, host, code)),
        )
    });
    format!(
        "{open}<p>Don't have Kizuna yet? <a href=\"{release}\">Get Kizuna</a>, \
         sign in, then choose <strong>Join with an invite</strong> and paste this \
         page's address, or type the code:</p>\
         <p style=\"font-size: 1.25rem; font-family: ui-monospace, monospace\">\
         <strong>{shown}</strong></p>",
        release = escape(&state.release_url),
    )
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt as _;

    use super::*;

    const RELEASES: &str = "https://example.com/releases";

    /// `GET path` with `Host: host`: status, its CSP, the page.
    async fn get_page(path: &str, host: Option<&str>) -> (u16, String, String) {
        let (status, headers, html) = get_from(path, host, "kizuna").await;
        let csp = headers
            .get(header::CONTENT_SECURITY_POLICY)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        (status, csp, html)
    }

    /// `GET uri` with `Host: host` from a server whose apps register `scheme`.
    async fn get_from(uri: &str, host: Option<&str>, scheme: &str) -> (u16, HeaderMap, String) {
        let mut request = axum::http::Request::builder().uri(uri);
        if let Some(host) = host {
            request = request.header(header::HOST, host);
        }
        let response = router(RELEASES.to_owned(), scheme.to_owned())
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), 1 << 16).await.unwrap();
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn the_page_is_never_indexed() {
        for path in ["/invite/8XK2-PQ7M-4D9R", "/invite/8XK2"] {
            let (_, headers, _) = get_from(path, Some("chat.example.org"), "kizuna").await;
            assert_eq!(
                headers.get("x-robots-tag").and_then(|v| v.to_str().ok()),
                Some("noindex, nofollow"),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn without_a_host_header_the_requests_authority_is_used() {
        // An HTTP/2 request names its server in `:authority`, the URI's.
        let uri = "https://chat.example.org/invite/8XK2-PQ7M-4D9R";
        let (status, _, html) = get_from(uri, None, "kizuna").await;
        assert_eq!(status, 200);
        assert!(
            html.contains("href=\"kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R\""),
            "{html}"
        );
    }

    #[tokio::test]
    async fn the_link_has_the_scheme_of_the_servers_apps() {
        let (_, _, html) = get_from(
            "/invite/8XK2-PQ7M-4D9R",
            Some("chat-dev.example.org"),
            "kizuna-dev",
        )
        .await;
        assert!(
            html.contains("href=\"kizuna-dev://chat-dev.example.org/invite/8XK2-PQ7M-4D9R\""),
            "{html}"
        );
    }

    #[tokio::test]
    async fn an_invite_link_offers_the_app_and_the_way_in_without_it() {
        let (status, csp, html) =
            get_page("/invite/8xk2-pq7m-4d9r", Some("chat.example.org")).await;
        assert_eq!(status, 200);
        assert!(csp.contains("default-src 'none'"), "{csp}");
        assert!(
            html.contains(TITLE.replace('\'', "&#39;").as_str()),
            "{html}"
        );
        assert!(
            html.contains("href=\"kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R\""),
            "{html}"
        );
        assert!(html.contains("Open in Kizuna"));
        assert!(html.contains(&format!("href=\"{RELEASES}\"")));
        assert!(html.contains("<strong>8XK2-PQ7M-4D9R</strong>"));
        assert!(!html.contains("<script"));
    }

    #[tokio::test]
    async fn a_host_that_isnt_a_name_gets_no_app_link() {
        for host in [None, Some("evil\"><script>x</script>"), Some("a b")] {
            let (status, _, html) = get_page("/invite/8XK2-PQ7M-4D9R", host).await;
            assert_eq!(status, 200);
            assert!(!html.contains("kizuna://"), "{host:?}: {html}");
            assert!(!html.contains("<script>"), "{host:?}");
            assert!(html.contains("<strong>8XK2-PQ7M-4D9R</strong>"));
        }
    }

    #[tokio::test]
    async fn a_code_that_isnt_whole_says_the_link_doesnt_work() {
        for path in [
            "/invite/8XK2",
            "/invite/%3Cscript%3E",
            "/invite/UUUU-UUUU-UUUU",
        ] {
            let (status, csp, html) = get_page(path, Some("chat.example.org")).await;
            assert_eq!(status, 404, "{path}");
            assert!(csp.contains("frame-ancestors 'none'"));
            assert!(html.contains("doesn&#39;t work"), "{html}");
            assert!(!html.contains("kizuna://") && !html.contains("<script"));
        }
    }
}
