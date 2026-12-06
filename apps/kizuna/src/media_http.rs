//! The file endpoints (slice 11.1; contract: `kizuna_contract_media`):
//! `POST /v1/media/uploads/{id}` takes a file's bytes with its upload
//! token (`Authorization: Bearer`), `GET /v1/media/files/{id}?token=`
//! serves them with a download grant's token. The work is
//! [`Workspaces::upload`] and [`Workspaces::download`]; this is HTTP.
//!
//! - **Upload:** no body limit here (the file's begun size is enforced as
//!   it streams, at most `SIZE_MAX`). The answer is the file
//!   (`media.v1.Attachment`, protobuf), or a status with a `MediaError`
//!   (JSON).
//! - **Download:** only `INLINE` types are shown in place; everything else
//!   downloads as `application/octet-stream` with `attachment`. Always
//!   `nosniff`, a sandboxing CSP, no referrer, no caching (the token is in
//!   the URL).

use axum::body::Body;
use axum::extract::{Path, RawQuery, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use kizuna_contract_media::{self as media, MediaError, MediaErrorCode, Message as _};
use uuid::Uuid;

use crate::workspaces::Workspaces;

/// Uploads streaming at once on a node: each holds up to three 5 MiB
/// parts, so a 2 GB node keeps well inside its memory.
pub const UPLOADS_AT_ONCE: usize = 8;

/// Where files go: the `[s3]` bucket, with no scanner yet (a ClamAV
/// adapter is a later slice). `None` if the bucket can't be set up:
/// uploads are refused, everything else works.
pub fn files(config: &kizuna_config::Config) -> Option<crate::workspaces::Files> {
    use kizuna_module_media::{Blobs, scan::NoScanner};
    match crate::probes::s3_store(&config.s3) {
        Ok(store) => Some(crate::workspaces::Files::new(
            Blobs::new(std::sync::Arc::new(store)),
            std::sync::Arc::new(NoScanner),
            UPLOADS_AT_ONCE,
        )),
        Err(e) => {
            tracing::error!(error = %e, "[s3] unusable: this server refuses uploads");
            None
        }
    }
}

/// The file routes.
pub fn router(workspaces: Workspaces) -> Router {
    Router::new()
        .route(media::UPLOAD_PATH, post(upload))
        .route(media::DOWNLOAD_PATH, get(download))
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state(workspaces)
}

fn status(code: MediaErrorCode) -> StatusCode {
    match code {
        MediaErrorCode::Expired => StatusCode::GONE,
        MediaErrorCode::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        MediaErrorCode::NotAllowed => StatusCode::UNSUPPORTED_MEDIA_TYPE,
        MediaErrorCode::Incomplete => StatusCode::BAD_REQUEST,
        MediaErrorCode::NotFound => StatusCode::NOT_FOUND,
        MediaErrorCode::Busy => StatusCode::TOO_MANY_REQUESTS,
        MediaErrorCode::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    }
}

fn failure(e: MediaError) -> Response {
    let busy = e.code == MediaErrorCode::Busy;
    let mut response = (status(e.code), Json(e)).into_response();
    if busy {
        response
            .headers_mut()
            .insert(RETRY_AFTER, HeaderValue::from_static("2"));
    }
    response
}

fn not_found() -> Response {
    failure(MediaError {
        code: MediaErrorCode::NotFound,
        message: "This file isn't available.".into(),
    })
}

/// The bearer token, if one was sent.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

async fn upload(
    State(workspaces): State<Workspaces>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Ok(id) = Uuid::parse_str(&id) else {
        return not_found();
    };
    let Some(token) = bearer(&headers) else {
        return failure(MediaError {
            code: MediaErrorCode::Expired,
            message: media::UPLOAD_EXPIRED.into(),
        });
    };
    match workspaces.upload(id, token, body.into_data_stream()).await {
        Ok(file) => (
            [(CONTENT_TYPE, HeaderValue::from_static(media::PROTOBUF))],
            file.encode_to_vec(),
        )
            .into_response(),
        Err(e) => failure(e),
    }
}

/// `token=` from a query string (tokens are hex: nothing to decode).
fn query_token(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
}

/// `Content-Disposition` for `name`: an ASCII fallback and the UTF-8 name
/// (RFC 6266 / RFC 8187).
fn disposition(inline: bool, name: &str) -> HeaderValue {
    let kind = if inline { "inline" } else { "attachment" };
    let name = if name.is_empty() { "file" } else { name };
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' && c != '%' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    HeaderValue::from_str(&format!(
        "{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

async fn download(
    State(workspaces): State<Workspaces>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let (Ok(id), Some(token)) = (Uuid::parse_str(&id), query_token(query.as_deref())) else {
        return not_found();
    };
    let file = match workspaces.download(id, token).await {
        Ok(file) => file,
        Err(e) => return failure(e),
    };
    let inline = media::INLINE.contains(&file.content_type.as_str());
    let content_type = if inline {
        HeaderValue::from_str(&file.content_type)
            .unwrap_or(HeaderValue::from_static("application/octet-stream"))
    } else {
        HeaderValue::from_static("application/octet-stream")
    };
    let mut response = Body::from_stream(file.body).into_response();
    let h = response.headers_mut();
    h.insert(CONTENT_TYPE, content_type);
    h.insert(CONTENT_LENGTH, HeaderValue::from(file.size));
    h.insert(CONTENT_DISPOSITION, disposition(inline, &file.filename));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_in_the_header() {
        assert_eq!(
            disposition(false, "deck.pdf"),
            "attachment; filename=\"deck.pdf\"; filename*=UTF-8''deck.pdf"
        );
        assert_eq!(
            disposition(true, "猫 \"a\".png"),
            "inline; filename=\"_ _a_.png\"; filename*=UTF-8''%E7%8C%AB%20%22a%22.png"
        );
        assert_eq!(
            disposition(false, ""),
            "attachment; filename=\"file\"; filename*=UTF-8''file"
        );
    }

    #[test]
    fn the_token_comes_from_the_query() {
        assert_eq!(query_token(Some("token=ab12")), Some("ab12"));
        assert_eq!(query_token(Some("x=1&token=cd")), Some("cd"));
        assert_eq!(query_token(Some("x=1")), None);
        assert_eq!(query_token(None), None);
    }

    #[test]
    fn errors_have_their_statuses() {
        let r = failure(MediaError {
            code: MediaErrorCode::Busy,
            message: "x".into(),
        });
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(r.headers()[RETRY_AFTER], "2");
        assert_eq!(status(MediaErrorCode::Expired), StatusCode::GONE);
    }
}
