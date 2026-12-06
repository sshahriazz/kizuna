//! The identity routes (contract: `kizuna-contract-identity`). JSON in and
//! out; every failure is an `ApiError` with a status that fits it.
//!
//! Limits per client address (a [`ClientIp`] extension the app adds; all
//! requests share one bucket without it): [`EXCHANGE_PER_MINUTE`] sign-ins
//! and [`OTHER_PER_MINUTE`] other requests. Bodies over [`MAX_BODY`] are
//! refused before parsing.

use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroU32;
use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use governor::clock::{Clock as _, DefaultClock};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use kizuna_contract_identity::{
    ApiError, ConfirmUsername, EXCHANGE_PATH, ExchangeRequest, ME_PATH, SCHEMA_VERSION,
    SIGN_IN_CONFIG_PATH, SIGN_OUT_PATH, SignedIn, USERNAME_PATH,
};

use crate::{Error, Identity, Resolved};

/// Sign-ins per client address per minute (burst: 5).
pub const EXCHANGE_PER_MINUTE: u32 = 10;
/// Other identity requests per client address per minute (burst: 20).
pub const OTHER_PER_MINUTE: u32 = 60;
/// The largest request body (an ID token is a few KiB).
pub const MAX_BODY: usize = 32 * 1024;

/// The client's address, as the app works it out (proxy header or peer).
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

pub(crate) struct Limits {
    exchange: DefaultKeyedRateLimiter<IpAddr>,
    other: DefaultKeyedRateLimiter<IpAddr>,
}

fn quota(per_minute: u32, burst: u32) -> Quota {
    let n = |v: u32| NonZeroU32::new(v).unwrap_or(NonZeroU32::MIN);
    Quota::per_minute(n(per_minute)).allow_burst(n(burst))
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            exchange: RateLimiter::keyed(quota(EXCHANGE_PER_MINUTE, 5)),
            other: RateLimiter::keyed(quota(OTHER_PER_MINUTE, 20)),
        }
    }
}

impl Limits {
    fn take(limiter: &DefaultKeyedRateLimiter<IpAddr>, ip: IpAddr) -> Result<(), Failure> {
        if limiter.len() > 10_000 {
            limiter.retain_recent();
        }
        limiter.check_key(&ip).map_err(|not_until| {
            Failure::RateLimited(not_until.wait_time_from(DefaultClock::default().now()))
        })
    }
}

/// An error on its way out.
enum Failure {
    Api(Error),
    RateLimited(Duration),
}

impl From<Error> for Failure {
    fn from(err: Error) -> Self {
        Self::Api(err)
    }
}

impl From<JsonRejection> for Failure {
    fn from(rejection: JsonRejection) -> Self {
        Self::Api(Error::Invalid(rejection.body_text()))
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        match self {
            Self::RateLimited(wait) => {
                let secs = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(header::RETRY_AFTER, secs.max(1).to_string())],
                    Json(ApiError {
                        code: kizuna_contract_identity::ErrorCode::RateLimited,
                        message: "Too many attempts. Wait a moment and try again.".to_owned(),
                        error_id: None,
                    }),
                )
                    .into_response()
            }
            Self::Api(err) => {
                let status = match &err {
                    Error::InvalidToken(_) | Error::Unauthenticated(_) => StatusCode::UNAUTHORIZED,
                    Error::AccountDisabled => StatusCode::FORBIDDEN,
                    Error::UsernameInvalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
                    Error::UsernameTaken | Error::UsernameFixed => StatusCode::CONFLICT,
                    Error::Invalid(_) => StatusCode::BAD_REQUEST,
                    Error::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
                };
                match &err {
                    Error::Unavailable(_) => {
                        tracing::error!(error = %err, "identity request failed")
                    }
                    Error::InvalidToken(_) => tracing::warn!(error = %err, "sign-in refused"),
                    _ => tracing::info!(error = %err, "identity request refused"),
                }
                let mut response = (
                    status,
                    Json(ApiError {
                        code: err.code(),
                        message: err.message(),
                        error_id: None,
                    }),
                )
                    .into_response();
                if status == StatusCode::UNAUTHORIZED {
                    response.headers_mut().insert(
                        header::WWW_AUTHENTICATE,
                        header::HeaderValue::from_static("Bearer"),
                    );
                }
                response
            }
        }
    }
}

/// The identity routes, ready to merge into the app's router.
pub fn router(identity: Identity) -> Router {
    Router::new()
        .route(SIGN_IN_CONFIG_PATH, get(sign_in_config))
        .route(EXCHANGE_PATH, post(exchange))
        .route(USERNAME_PATH, post(confirm_username))
        .route(ME_PATH, get(me))
        .route(SIGN_OUT_PATH, post(sign_out))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(identity)
}

fn ip(client: Option<Extension<ClientIp>>) -> IpAddr {
    client.map_or(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        |Extension(ClientIp(ip))| ip,
    )
}

async fn sign_in_config(
    State(identity): State<Identity>,
    client: Option<Extension<ClientIp>>,
) -> Result<Response, Failure> {
    Limits::take(&identity.0.limits.other, ip(client))?;
    Ok(Json(identity.sign_in_config()).into_response())
}

async fn exchange(
    State(identity): State<Identity>,
    client: Option<Extension<ClientIp>>,
    body: Result<Json<ExchangeRequest>, JsonRejection>,
) -> Result<Response, Failure> {
    let from = client.as_ref().map(|Extension(ClientIp(ip))| *ip);
    Limits::take(&identity.0.limits.exchange, ip(client))?;
    let Json(request) = body?;
    let session = identity
        .exchange_from(&request.id_token, &request.device, from)
        .await?;
    tracing::info!(
        principal = %session.principal.id,
        session = %session.session_id,
        device = %session.device_id,
        created = session.created,
        "signed in"
    );
    Ok(Json(SignedIn {
        schema: SCHEMA_VERSION,
        session_token: session.token,
        session_id: session.session_id.to_string(),
        device_id: session.device_id.to_string(),
        principal: session.principal,
        created: session.created,
    })
    .into_response())
}

/// The session in `Authorization: Bearer <token>`.
async fn session(identity: &Identity, headers: &HeaderMap) -> Result<Resolved, Failure> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(Error::Unauthenticated(crate::SessionEnd::Unknown))?;
    Ok(identity.resolve(token.trim()).await?)
}

async fn confirm_username(
    State(identity): State<Identity>,
    client: Option<Extension<ClientIp>>,
    headers: HeaderMap,
    body: Result<Json<ConfirmUsername>, JsonRejection>,
) -> Result<Response, Failure> {
    Limits::take(&identity.0.limits.other, ip(client))?;
    let me = session(&identity, &headers).await?;
    let Json(request) = body?;
    let principal = identity
        .store()
        .confirm_username(me.principal_id, &request.username)
        .await?;
    tracing::info!(principal = %me.principal_id, "username confirmed");
    Ok(Json(principal).into_response())
}

async fn me(
    State(identity): State<Identity>,
    client: Option<Extension<ClientIp>>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    Limits::take(&identity.0.limits.other, ip(client))?;
    let me = session(&identity, &headers).await?;
    let principal = identity
        .store()
        .principal(me.principal_id)
        .await?
        .ok_or(Error::Unauthenticated(crate::SessionEnd::Unknown))?;
    Ok(Json(principal).into_response())
}

async fn sign_out(
    State(identity): State<Identity>,
    client: Option<Extension<ClientIp>>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    Limits::take(&identity.0.limits.other, ip(client))?;
    let me = session(&identity, &headers).await?;
    identity.sign_out(me.session_id).await?;
    tracing::info!(session = %me.session_id, "signed out");
    Ok(StatusCode::NO_CONTENT.into_response())
}
