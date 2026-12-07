//! `GET` / `POST /v1/email/unsubscribe?t=…` (slice 13.4): the digest's
//! one-click unsubscribe. No session: the signed token says whose.
//!
//! - `GET` (a person following the link) shows one button; nothing changes
//!   until it is pressed, so link scanners in mail systems can't turn it
//!   off.
//! - `POST` (the button, or a mail client's one-click unsubscribe, RFC 8058:
//!   body `List-Unsubscribe=One-Click`) turns the digest off, and the
//!   person's sessions hear their preferences changed.
//!
//! A bad token is refused before anything is read. The pages are tiny,
//! self-contained HTML: no scripts, no outside resources, not framed, not
//! cached, no referrer (the token is in the address).

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use kizuna_contract_readstate::{self as contract, Message as _, UNSUBSCRIBE_PATH};

use crate::gateway::registry::{Push, Sessions};
use crate::workspaces::Workspaces;

#[derive(Clone)]
struct Unsubscribe {
    workspaces: Workspaces,
    sessions: Sessions,
}

/// The unsubscribe route.
pub fn router(workspaces: Workspaces, sessions: Sessions) -> Router {
    Router::new()
        .route(UNSUBSCRIBE_PATH, get(ask).post(confirm))
        .with_state(Unsubscribe {
            workspaces,
            sessions,
        })
}

/// The token in the link (`t=`): hex, so taken as it is.
fn token(uri: &Uri) -> Option<&str> {
    uri.query()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("t="))
        .filter(|t| !t.is_empty() && t.len() <= 256 && t.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn page(status: StatusCode, title: &str, body: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{title}</title></head>\
         <body style=\"font-family: system-ui, sans-serif; max-width: 32rem; margin: 4rem auto; padding: 0 1rem\">\
         <h1 style=\"font-size: 1.4rem\">{title}</h1>{body}</body></html>"
    );
    let mut response = (status, html).into_response();
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

fn bad_link() -> Response {
    page(
        StatusCode::BAD_REQUEST,
        "This link doesn't work",
        "<p>Change the email digest in Kizuna: Settings › Notifications.</p>",
    )
}

async fn ask(State(state): State<Unsubscribe>, uri: Uri) -> Response {
    let Some(t) = token(&uri) else {
        return bad_link();
    };
    if !state.workspaces.digest_token_ok(t) {
        return bad_link();
    }
    page(
        StatusCode::OK,
        "Stop the Kizuna email digest?",
        &format!(
            "<p>You won't get the digest of unread mentions and direct messages any more.</p>\
             <form method=\"post\" action=\"{UNSUBSCRIBE_PATH}?t={t}\">\
             <button type=\"submit\" style=\"font-size: 1rem; padding: .5rem 1rem\">Unsubscribe</button></form>"
        ),
    )
}

async fn confirm(State(state): State<Unsubscribe>, uri: Uri) -> Response {
    let Some(t) = token(&uri) else {
        return bad_link();
    };
    match state.workspaces.unsubscribe_digest(t).await {
        Ok(Some((person, prefs))) => {
            let push = Push::new(contract::NOTIFICATION_PREFS_UPDATED, prefs.encode_to_vec());
            state.sessions.push_to(person, uuid::Uuid::nil(), &push);
            page(
                StatusCode::OK,
                "You're unsubscribed",
                "<p>No more email digests. Turn it back on in Kizuna: Settings › Notifications.</p>",
            )
        }
        Ok(None) => bad_link(),
        Err(e) => {
            tracing::warn!(error = %e, "unsubscribe failed");
            page(
                StatusCode::SERVICE_UNAVAILABLE,
                "Try again in a moment",
                "<p>Kizuna couldn't save that just now.</p>",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_hex_token_is_taken() {
        let uri = |s: &str| s.parse::<Uri>().unwrap();
        assert_eq!(token(&uri("/v1/email/unsubscribe?t=ab12")), Some("ab12"));
        assert_eq!(
            token(&uri("/v1/email/unsubscribe?x=1&t=ab12")),
            Some("ab12")
        );
        for bad in [
            "/v1/email/unsubscribe",
            "/v1/email/unsubscribe?t=",
            "/v1/email/unsubscribe?t=%3Cscript%3E",
            "/v1/email/unsubscribe?t=zz",
        ] {
            assert_eq!(token(&uri(bad)), None, "{bad}");
        }
    }
}
