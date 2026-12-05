//! `GET /v1/invites/{code}` (slice 4.2; contract:
//! `kizuna_contract_directory::invites`): an invite before signing in, so
//! the app can show where it leads and whether it still works. No session.
//!
//! Limited per client address (the same address the identity routes use,
//! from the app's `client_ip` middleware): 20 lookups a minute, 10 at once.
//! With 60-bit codes that is no help to anyone guessing; it keeps a client
//! from hammering the database.

use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroU32;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use governor::clock::{Clock as _, DefaultClock};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use kizuna_contract_directory::invites::{InviteError, InviteErrorCode, PREVIEW_PATH};
use kizuna_module_identity::http::ClientIp;

use crate::workspaces::{Error, Workspaces};

#[derive(Clone)]
struct Preview {
    workspaces: Workspaces,
    limiter: Arc<DefaultKeyedRateLimiter<IpAddr>>,
}

/// The preview route (merge it under the app's `client_ip` layer).
pub fn router(workspaces: Workspaces) -> Router {
    let quota = Quota::per_minute(NonZeroU32::new(20).expect("non-zero"))
        .allow_burst(NonZeroU32::new(10).expect("non-zero"));
    Router::new()
        .route(PREVIEW_PATH, get(preview))
        .with_state(Preview {
            workspaces,
            limiter: Arc::new(RateLimiter::keyed(quota)),
        })
}

fn failure(
    status: StatusCode,
    code: InviteErrorCode,
    message: &str,
    retry: Option<u64>,
) -> Response {
    (
        status,
        Json(InviteError {
            code,
            message: message.to_owned(),
            retry_after_ms: retry,
        }),
    )
        .into_response()
}

async fn preview(
    State(state): State<Preview>,
    client: Option<Extension<ClientIp>>,
    Path(code): Path<String>,
) -> Response {
    let ip = client.map_or(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        |Extension(ClientIp(ip))| ip,
    );
    if state.limiter.len() > 10_000 {
        state.limiter.retain_recent();
    }
    if let Err(not_until) = state.limiter.check_key(&ip) {
        let wait = not_until.wait_time_from(DefaultClock::default().now());
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            InviteErrorCode::RateLimited,
            "Too many invite lookups. Try again in a moment.",
            Some(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)),
        );
    }
    match state.workspaces.preview_invite(&code).await {
        Ok(p) => Json(p).into_response(),
        Err(Error::Invalid(why)) => failure(
            StatusCode::BAD_REQUEST,
            InviteErrorCode::Invalid,
            &why,
            None,
        ),
        Err(Error::NotFound(why)) => {
            failure(StatusCode::NOT_FOUND, InviteErrorCode::Unknown, &why, None)
        }
        Err(e) => {
            tracing::error!(error = %e, "invite preview failed");
            failure(
                StatusCode::SERVICE_UNAVAILABLE,
                InviteErrorCode::Unavailable,
                "Invites can't be looked up right now. Try again shortly.",
                None,
            )
        }
    }
}
