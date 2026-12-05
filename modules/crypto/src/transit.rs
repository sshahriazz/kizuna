//! OpenBao Transit as the KEK (ADR 034): `transit/encrypt/<key>` wraps a
//! new data key, `transit/decrypt/<key>` with `batch_input` unwraps many in
//! one round trip. The key itself never leaves OpenBao.
//!
//! - **Login.** The server logs in with its AppRole (the credentials
//!   configuration already reads) and keeps the token. It logs in again
//!   once two thirds of the token's lease have passed, and once more on a
//!   403 (a token revoked or expired early). A replaced token is revoked
//!   (`auth/token/revoke-self`, after in-flight calls had time to finish),
//!   so tokens don't pile up in OpenBao. One login at a time; calls run
//!   concurrently.
//! - **Failing fast.** When OpenBao can't be reached, a login fails, or a
//!   403 persists after a fresh login, every call fails at once for
//!   [`BACKOFF`] instead of each waiting out its own [`TIMEOUT`]; cached
//!   data keys keep working meanwhile.
//! - **Secrets.** The token, the AppRole's secret and data keys are never
//!   logged. The buffers this code builds or decodes them into wipe
//!   themselves when dropped (request bodies are handed to the HTTP client
//!   as `Bytes` owning a wiping buffer; replies are parsed into small
//!   structs, not a JSON tree). Copies the HTTP and TLS libraries make
//!   internally are beyond its reach.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Deserializer, Serialize};
use tokio::sync::Mutex;
use tokio::time::Instant;
use zeroize::Zeroizing;

use crate::kek::{Kek, KekError, Plain, Wrapped, version_of};
use crate::metrics;

/// How long one OpenBao call may take.
pub const TIMEOUT: Duration = Duration::from_secs(3);
/// After OpenBao failed (unreachable, a failed login, a lasting 403), how
/// long calls fail at once rather than try again.
pub const BACKOFF: Duration = Duration::from_secs(5);
/// Used when a login doesn't say how long its token lasts.
const DEFAULT_LEASE: Duration = Duration::from_secs(3_600);
/// Never renew more often than this.
const MIN_RENEW: Duration = Duration::from_secs(10);

/// Where Transit is and how to log in.
pub struct TransitConfig {
    /// OpenBao's address (`[openbao] url`).
    pub url: String,
    /// The Transit key (`[openbao] transit_key`, `kizuna-<env>-kek`).
    pub key: String,
    pub role_id: Zeroizing<String>,
    pub secret_id: Zeroizing<String>,
}

impl std::fmt::Debug for TransitConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransitConfig")
            .field("url", &self.url)
            .field("key", &self.key)
            .field("role_id", &"[redacted]")
            .field("secret_id", &"[redacted]")
            .finish()
    }
}

/// A string from a reply that is wiped when dropped (a token, a data key
/// in base64).
struct Secret(Zeroizing<String>);

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(|s| Self(Zeroizing::new(s)))
    }
}

/// What every OpenBao reply may carry.
#[derive(Deserialize)]
struct Reply<T> {
    #[serde(default = "Option::default")]
    data: Option<T>,
    #[serde(default = "Option::default")]
    auth: Option<Auth>,
    /// OpenBao's reasons, for the log (they never carry secrets).
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct Auth {
    client_token: Secret,
    #[serde(default)]
    lease_duration: u64,
}

#[derive(Deserialize)]
struct Encrypted {
    ciphertext: String,
}

#[derive(Deserialize)]
struct Decrypted {
    batch_results: Vec<DecryptedItem>,
}

#[derive(Deserialize)]
struct DecryptedItem {
    #[serde(default)]
    plaintext: Option<Secret>,
}

/// No `data` expected (a login).
#[derive(Deserialize)]
struct Nothing {}

#[derive(Serialize)]
struct Login<'a> {
    role_id: &'a str,
    secret_id: &'a str,
}

#[derive(Serialize)]
struct Encrypt<'a> {
    plaintext: &'a str,
}

#[derive(Serialize)]
struct DecryptBatch<'a> {
    batch_input: Vec<DecryptInput<'a>>,
}

#[derive(Serialize)]
struct DecryptInput<'a> {
    ciphertext: &'a str,
}

/// `value` as JSON in a buffer that wipes itself, handed over as `Bytes`
/// that own it (so the HTTP client's copy is that buffer, wiped when sent
/// and dropped). `room`: enough capacity that it never reallocates.
fn secret_json(value: &impl Serialize, room: usize) -> Result<Bytes, KekError> {
    let mut buf = Zeroizing::new(Vec::with_capacity(room));
    serde_json::to_writer(&mut *buf, value)
        .map_err(|e| KekError(format!("encoding a Transit request: {e}")))?;
    Ok(Bytes::from_owner(buf))
}

/// `bytes` parsed as `T`, the raw reply wiped afterwards.
fn parse<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Reply<T> {
    serde_json::from_slice(bytes).unwrap_or(Reply {
        data: None,
        auth: None,
        errors: Vec::new(),
    })
}

/// OpenBao's `errors`, for the log.
fn reasons(errors: &[String]) -> String {
    if errors.is_empty() {
        String::new()
    } else {
        format!(" ({})", errors.join("; "))
    }
}

/// A transport error, short (the URLs carry no secrets: the token travels
/// in a header).
fn transport(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".to_owned()
    } else if e.is_connect() {
        "can't connect".to_owned()
    } else {
        e.to_string()
    }
}

struct Token {
    value: Zeroizing<String>,
    renew_at: Instant,
}

/// The Transit client. Cheap to share (`Arc`).
pub struct Transit {
    http: reqwest::Client,
    base: String,
    key: String,
    role_id: Zeroizing<String>,
    secret_id: Zeroizing<String>,
    token: Mutex<Option<Arc<Token>>>,
    /// Until when calls fail at once, and why.
    down: std::sync::Mutex<Option<(Instant, String)>>,
    /// How long a replaced token is kept before it is revoked.
    revoke_after: Duration,
}

impl Transit {
    /// A client for `config`; it logs in on first use, never here.
    ///
    /// # Errors
    /// The HTTP client can't be built.
    pub fn new(config: TransitConfig) -> Result<Self, KekError> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| KekError(format!("building the OpenBao client: {e}")))?;
        Ok(Self {
            http,
            base: config.url.trim_end_matches('/').to_owned(),
            key: config.key,
            role_id: config.role_id,
            secret_id: config.secret_id,
            token: Mutex::new(None),
            down: std::sync::Mutex::new(None),
            revoke_after: TIMEOUT,
        })
    }

    /// The failure still being backed off from, if any.
    fn backing_off(&self) -> Option<KekError> {
        let down = self
            .down
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        down.as_ref()
            .filter(|(until, _)| *until > Instant::now())
            .map(|(_, why)| KekError(format!("{why} (not retried for a moment)")))
    }

    /// Fails calls at once for [`BACKOFF`] (`Some`), or no more (`None`).
    fn mark(&self, failure: Option<&KekError>) {
        let mut down = self
            .down
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *down = failure.map(|e| (Instant::now() + BACKOFF, e.0.clone()));
    }

    async fn login(&self) -> Result<Token, KekError> {
        let started = Instant::now();
        let result = async {
            let body = secret_json(
                &Login {
                    role_id: &self.role_id,
                    secret_id: &self.secret_id,
                },
                2 * (self.role_id.len() + self.secret_id.len()) + 64,
            )?;
            let response = self
                .http
                .post(format!("{}/v1/auth/approle/login", self.base))
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body)
                .send()
                .await
                .map_err(|e| KekError(format!("OpenBao login: {}", transport(&e))))?;
            let status = response.status();
            let raw = Zeroizing::new(
                response
                    .bytes()
                    .await
                    .map(|b| b.to_vec())
                    .unwrap_or_default(),
            );
            let reply = parse::<Nothing>(&raw);
            if !status.is_success() {
                return Err(KekError(format!(
                    "OpenBao login: HTTP {status}{}",
                    reasons(&reply.errors)
                )));
            }
            let auth = reply
                .auth
                .filter(|a| !a.client_token.0.is_empty())
                .ok_or_else(|| KekError("OpenBao login: no client token".into()))?;
            let lease = Some(auth.lease_duration)
                .filter(|s| *s > 0)
                .map_or(DEFAULT_LEASE, Duration::from_secs);
            Ok(Token {
                value: auth.client_token.0,
                renew_at: Instant::now() + (lease * 2 / 3).max(MIN_RENEW),
            })
        }
        .await;
        metrics::transit("login", result.is_ok(), started.elapsed());
        result
    }

    /// Revokes `old` once calls that took it have had time to finish (best
    /// effort: it expires anyway).
    fn revoke_later(&self, old: Arc<Token>) {
        let http = self.http.clone();
        let url = format!("{}/v1/auth/token/revoke-self", self.base);
        let after = self.revoke_after;
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            let started = Instant::now();
            let revoked = http
                .post(url)
                .header("X-Vault-Token", old.value.as_str())
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            metrics::transit("revoke", revoked, started.elapsed());
        });
    }

    /// The token to use: the current one while it is good, else a new
    /// login. `stale` is one the server refused: never handed out again.
    async fn token(&self, stale: Option<&Arc<Token>>) -> Result<Arc<Token>, KekError> {
        let mut held = self.token.lock().await;
        if let Some(t) = held.as_ref()
            && t.renew_at > Instant::now()
            && !stale.is_some_and(|s| Arc::ptr_eq(s, t))
        {
            return Ok(Arc::clone(t));
        }
        // Waiters behind a login that just failed fail too, at once.
        if let Some(e) = self.backing_off() {
            return Err(e);
        }
        // Logging in while holding the lock: callers wait for one login.
        let fresh = match self.login().await {
            Ok(t) => Arc::new(t),
            Err(e) => {
                self.mark(Some(&e));
                return Err(e);
            }
        };
        if let Some(old) = held.replace(Arc::clone(&fresh)) {
            self.revoke_later(old);
        }
        Ok(fresh)
    }

    async fn post(
        &self,
        path: &str,
        token: &Token,
        body: Bytes,
    ) -> Result<(reqwest::StatusCode, Zeroizing<Vec<u8>>), KekError> {
        let response = self
            .http
            .post(format!("{}/v1/{path}", self.base))
            .header("X-Vault-Token", token.value.as_str())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| KekError(format!("OpenBao {path}: {}", transport(&e))))?;
        let status = response.status();
        let raw = Zeroizing::new(
            response
                .bytes()
                .await
                .map(|b| b.to_vec())
                .unwrap_or_default(),
        );
        Ok((status, raw))
    }

    /// One Transit call; on a 403, a new login and one more try. A 400
    /// is accepted for a batch (`batch`), whose items say what failed.
    async fn call<T: for<'de> Deserialize<'de>>(
        &self,
        op: &'static str,
        body: Bytes,
        batch: bool,
    ) -> Result<T, KekError> {
        let started = Instant::now();
        let path = format!("transit/{op}/{}", self.key);
        let result = async {
            if let Some(e) = self.backing_off() {
                return Err(e);
            }
            let token = self.token(None).await?;
            let sent = self.post(&path, &token, body.clone()).await;
            let (mut status, mut raw) = sent.inspect_err(|e| self.mark(Some(e)))?;
            if status == reqwest::StatusCode::FORBIDDEN {
                let token = self.token(Some(&token)).await?;
                let sent = self.post(&path, &token, body).await;
                (status, raw) = sent.inspect_err(|e| self.mark(Some(e)))?;
            }
            let reply = parse::<T>(&raw);
            let accepted = status.is_success()
                || (batch && status == reqwest::StatusCode::BAD_REQUEST && reply.data.is_some());
            match reply.data {
                Some(data) if accepted => {
                    self.mark(None);
                    Ok(data)
                }
                _ => {
                    let e = KekError(format!(
                        "OpenBao {path}: HTTP {status}{}",
                        reasons(&reply.errors)
                    ));
                    if status == reqwest::StatusCode::FORBIDDEN {
                        // Refused with a fresh token: the policy, not the
                        // token. Asking again won't help for a while.
                        self.mark(Some(&e));
                    }
                    Err(e)
                }
            }
        }
        .await;
        metrics::transit(op, result.is_ok(), started.elapsed());
        result
    }
}

impl Kek for Transit {
    fn name(&self) -> &str {
        &self.key
    }

    fn wrap<'a>(&'a self, dek: &'a [u8]) -> BoxFuture<'a, Result<Wrapped, KekError>> {
        Box::pin(async move {
            let mut plaintext = Zeroizing::new(String::with_capacity(dek.len().div_ceil(3) * 4));
            STANDARD.encode_string(dek, &mut plaintext);
            let body = secret_json(
                &Encrypt {
                    plaintext: &plaintext,
                },
                plaintext.len() + 32,
            )?;
            let reply: Encrypted = self.call("encrypt", body, false).await?;
            let ciphertext = reply.ciphertext.into_bytes();
            let version = version_of(&ciphertext)
                .ok_or_else(|| KekError("Transit encrypt: no key version".into()))?;
            Ok(Wrapped {
                ciphertext,
                version,
            })
        })
    }

    fn unwrap<'a>(
        &'a self,
        wrapped: &'a [Vec<u8>],
    ) -> BoxFuture<'a, Result<Vec<Option<Plain>>, KekError>> {
        Box::pin(async move {
            if wrapped.is_empty() {
                return Ok(Vec::new());
            }
            let inputs: Vec<DecryptInput<'_>> = wrapped
                .iter()
                .map(|w| DecryptInput {
                    // Transit's ciphertexts are ASCII; anything else fails
                    // as that item.
                    ciphertext: std::str::from_utf8(w).unwrap_or(""),
                })
                .collect();
            let body = serde_json::to_vec(&DecryptBatch {
                batch_input: inputs,
            })
            .map_err(|e| KekError(format!("encoding a Transit request: {e}")))?;
            let reply: Decrypted = self.call("decrypt", Bytes::from(body), true).await?;
            if reply.batch_results.len() != wrapped.len() {
                return Err(KekError("Transit decrypt: results don't match".into()));
            }
            Ok(reply
                .batch_results
                .into_iter()
                .map(|item| {
                    let b64 = item.plaintext?;
                    let mut plain = Zeroizing::new(Vec::with_capacity(b64.0.len() * 3 / 4 + 3));
                    STANDARD.decode_vec(b64.0.as_bytes(), &mut plain).ok()?;
                    Some(plain)
                })
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    //! Against a small fake OpenBao (axum on a spare port): login, renewal
    //! and revoking the replaced token, a 403 that needs a new login,
    //! batches, and a server that's gone (failing fast after).
    //! A real OpenBao: `tests/keys.rs` (`KIZUNA_TEST_OPENBAO_URL`).

    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Json;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;
    use serde_json::{Value, json};

    use super::*;

    #[derive(Default)]
    struct Fake {
        logins: AtomicUsize,
        /// Refuse the next request with 403 (a token revoked early).
        refuse: AtomicUsize,
        lease: u64,
        /// Tokens revoked (`revoke-self`).
        revoked: std::sync::Mutex<Vec<String>>,
        /// Transit requests seen.
        requests: AtomicUsize,
    }

    async fn revoke_self(State(f): State<Arc<Fake>>, headers: HeaderMap) -> StatusCode {
        let token = headers
            .get("x-vault-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        f.revoked.lock().unwrap().push(token);
        StatusCode::NO_CONTENT
    }

    async fn login(
        State(f): State<Arc<Fake>>,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        if body["secret_id"] != "s3cret" {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"errors": ["invalid secret id"]})),
            );
        }
        let n = f.logins.fetch_add(1, Ordering::SeqCst) + 1;
        (
            StatusCode::OK,
            Json(json!({"auth": {"client_token": format!("t{n}"), "lease_duration": f.lease}})),
        )
    }

    fn authorised(f: &Fake, headers: &HeaderMap) -> bool {
        f.requests.fetch_add(1, Ordering::SeqCst);
        let current = format!("t{}", f.logins.load(Ordering::SeqCst));
        if f.refuse
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return false;
        }
        headers.get("x-vault-token").and_then(|v| v.to_str().ok()) == Some(current.as_str())
    }

    async fn encrypt(
        State(f): State<Arc<Fake>>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        if !authorised(&f, &headers) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"errors": ["permission denied"]})),
            );
        }
        let p = body["plaintext"].as_str().unwrap_or_default();
        (
            StatusCode::OK,
            Json(json!({"data": {"ciphertext": format!("vault:v2:{p}")}})),
        )
    }

    async fn decrypt(
        State(f): State<Arc<Fake>>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        if !authorised(&f, &headers) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"errors": ["permission denied"]})),
            );
        }
        let mut failed = false;
        let results: Vec<Value> = body["batch_input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                match i["ciphertext"]
                    .as_str()
                    .and_then(|c| c.strip_prefix("vault:v2:"))
                {
                    Some(p) => json!({"plaintext": p}),
                    None => {
                        failed = true;
                        json!({"error": "invalid ciphertext"})
                    }
                }
            })
            .collect();
        let status = if failed {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::OK
        };
        (status, Json(json!({"data": {"batch_results": results}})))
    }

    async fn serve(lease: u64) -> (String, Arc<Fake>) {
        let fake = Arc::new(Fake {
            lease,
            ..Fake::default()
        });
        let app = axum::Router::new()
            .route("/v1/auth/approle/login", post(login))
            .route("/v1/transit/encrypt/kizuna-test-kek", post(encrypt))
            .route("/v1/transit/decrypt/kizuna-test-kek", post(decrypt))
            .route("/v1/auth/token/revoke-self", post(revoke_self))
            .with_state(Arc::clone(&fake));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(axum::serve(listener, app).into_future());
        (url, fake)
    }

    fn transit(url: &str, secret: &str) -> Transit {
        Transit::new(TransitConfig {
            url: format!("{url}/"),
            key: "kizuna-test-kek".into(),
            role_id: Zeroizing::new("role".into()),
            secret_id: Zeroizing::new(secret.into()),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn wraps_and_unwraps_in_batches_with_one_login() {
        let (url, fake) = serve(3_600).await;
        let t = transit(&url, "s3cret");
        let a = t.wrap(b"key one").await.unwrap();
        assert_eq!(a.version, 2);
        assert!(a.ciphertext.starts_with(b"vault:v2:"));
        let b = t.wrap(b"key two").await.unwrap();
        let out = t
            .unwrap(&[a.ciphertext, b"garbage".to_vec(), b.ciphertext])
            .await
            .unwrap();
        let out: Vec<Option<&[u8]>> = out
            .iter()
            .map(|p| p.as_deref().map(Vec::as_slice))
            .collect();
        assert_eq!(out, [Some(&b"key one"[..]), None, Some(&b"key two"[..])]);
        assert_eq!(fake.logins.load(Ordering::SeqCst), 1, "the token is kept");
        assert!(t.unwrap(&[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_refused_token_is_replaced_once() {
        let (url, fake) = serve(3_600).await;
        let t = transit(&url, "s3cret");
        t.wrap(b"k").await.unwrap();
        fake.refuse.store(1, Ordering::SeqCst);
        t.wrap(b"k").await.expect("logged in again and retried");
        assert_eq!(fake.logins.load(Ordering::SeqCst), 2);
        fake.refuse.store(2, Ordering::SeqCst);
        let err = t.wrap(b"k").await.unwrap_err();
        assert!(
            err.0.contains("403") && err.0.contains("permission denied"),
            "{err}"
        );
        // Refused even with a fresh token: not asked again for a while.
        let seen = fake.requests.load(Ordering::SeqCst);
        let err = t.wrap(b"k").await.unwrap_err();
        assert!(err.0.contains("not retried"), "{err}");
        assert_eq!(fake.requests.load(Ordering::SeqCst), seen);
    }

    #[tokio::test]
    async fn a_replaced_token_is_revoked() {
        let (url, fake) = serve(1).await;
        let mut t = transit(&url, "s3cret");
        t.revoke_after = Duration::ZERO;
        t.wrap(b"k").await.unwrap();
        tokio::time::pause();
        tokio::time::advance(MIN_RENEW + Duration::from_secs(1)).await;
        tokio::time::resume();
        t.wrap(b"k").await.unwrap();
        for _ in 0..200 {
            if !fake.revoked.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(*fake.revoked.lock().unwrap(), ["t1"], "the old one only");
    }

    #[tokio::test]
    async fn an_unreachable_openbao_fails_fast_then_is_tried_again() {
        let t = transit("http://127.0.0.1:9", "s3cret");
        let first = t.wrap(b"k").await.unwrap_err();
        assert!(first.0.contains("can't connect"), "{first}");
        let started = std::time::Instant::now();
        let again = t.unwrap(&[b"vault:v1:x".to_vec()]).await.unwrap_err();
        assert!(again.0.contains("not retried"), "{again}");
        assert!(started.elapsed() < Duration::from_millis(50));
        tokio::time::pause();
        tokio::time::advance(BACKOFF + Duration::from_secs(1)).await;
        tokio::time::resume();
        let later = t.wrap(b"k").await.unwrap_err();
        assert!(
            later.0.contains("can't connect") && !later.0.contains("not retried"),
            "tried again: {later}"
        );
    }

    #[tokio::test]
    async fn a_short_lease_is_renewed_before_it_ends() {
        let (url, fake) = serve(1).await;
        let t = transit(&url, "s3cret");
        t.wrap(b"k").await.unwrap();
        t.wrap(b"k").await.unwrap();
        assert_eq!(fake.logins.load(Ordering::SeqCst), 1, "10 s at least");
        tokio::time::pause();
        tokio::time::advance(MIN_RENEW + Duration::from_secs(1)).await;
        tokio::time::resume();
        t.wrap(b"k").await.unwrap();
        assert_eq!(fake.logins.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn bad_credentials_and_a_missing_server_are_errors_without_secrets() {
        let (url, _) = serve(3_600).await;
        let err = transit(&url, "wrong").wrap(b"k").await.unwrap_err();
        assert!(
            err.0.contains("400") && err.0.contains("invalid secret id"),
            "{err}"
        );
        assert!(!err.0.contains("wrong"));
        let gone = transit("http://127.0.0.1:9", "s3cret")
            .wrap(b"k")
            .await
            .unwrap_err();
        assert!(gone.0.contains("login"), "{gone}");
    }

    #[test]
    fn the_config_never_prints_its_secrets() {
        let c = TransitConfig {
            url: "https://vault.example".into(),
            key: "k".into(),
            role_id: Zeroizing::new("role-123".into()),
            secret_id: Zeroizing::new("s3cret".into()),
        };
        let shown = format!("{c:?}");
        assert!(
            !shown.contains("s3cret") && !shown.contains("role-123"),
            "{shown}"
        );
    }
}
