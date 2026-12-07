//! The data export's download (slice 14.1; contract:
//! `kizuna_contract_compliance`): `GET /v1/compliance/exports/{id}` with
//! `Authorization: Bearer` and the session token of the person who asked
//! for it. The work is [`Workspaces::download_export`]; this is HTTP.
//!
//! The archive streams as it is opened (`application/zip`, as an
//! attachment); never cached, never sniffed, no referrer. A missing or
//! ended session is 401; not theirs, not ready or expired is one 404;
//! storage or keys down is 503. Answers other than the archive are plain
//! text.

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE,
    REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use kizuna_contract_compliance as contract;
use kizuna_module_identity::Identity;
use uuid::Uuid;

use crate::workspaces::{Error, Workspaces};

#[derive(Clone)]
struct Exports {
    workspaces: Workspaces,
    identity: Identity,
}

/// The export route.
pub fn router(workspaces: Workspaces, identity: Identity) -> Router {
    Router::new()
        .route(contract::EXPORT_PATH, get(download))
        .with_state(Exports {
            workspaces,
            identity,
        })
}

fn plain(status: StatusCode, why: &'static str) -> Response {
    (
        status,
        [
            (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
        ],
        why,
    )
        .into_response()
}

fn not_found() -> Response {
    plain(StatusCode::NOT_FOUND, "This export isn't available.")
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

async fn download(
    State(exports): State<Exports>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(token) = bearer(&headers) else {
        return plain(StatusCode::UNAUTHORIZED, "Sign in first.");
    };
    let Ok(who) = exports.identity.resolve(token).await else {
        return plain(StatusCode::UNAUTHORIZED, "Sign in first.");
    };
    let Ok(id) = Uuid::parse_str(&id) else {
        return not_found();
    };
    match exports
        .workspaces
        .download_export(id, who.principal_id)
        .await
    {
        Ok(archive) => (
            StatusCode::OK,
            [
                (
                    CONTENT_TYPE,
                    HeaderValue::from_static(contract::EXPORT_CONTENT_TYPE),
                ),
                (CONTENT_LENGTH, HeaderValue::from(archive.size)),
                (
                    CONTENT_DISPOSITION,
                    HeaderValue::from_static("attachment; filename=\"kizuna-export.zip\""),
                ),
                (CACHE_CONTROL, HeaderValue::from_static("no-store")),
                (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
                (REFERRER_POLICY, HeaderValue::from_static("no-referrer")),
            ],
            Body::from_stream(archive.body),
        )
            .into_response(),
        Err(Error::NotFound(_)) => not_found(),
        Err(e) => {
            tracing::warn!(error = %e, "an export download failed");
            plain(StatusCode::SERVICE_UNAVAILABLE, contract::CANT_EXPORT_NOW)
        }
    }
}
