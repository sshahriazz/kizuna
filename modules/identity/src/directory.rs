//! Who may still sign in, as the identity server sees it (slice 3.3, ADR
//! 027): the `AccountDirectory` port behind the 10-minute re-check
//! ([`crate::Identity::recheck`]). [`ZitadelDirectory`] asks ZITADEL with
//! kizuna's read-only service user `kizuna-server`; [`FakeDirectory`] is for
//! tests.
//!
//! The service user signs in with its key (OAuth JWT profile, RFC 7523: a
//! short JWT signed with the key, traded for an access token that is kept
//! until a minute before it expires), then reads the accounts in batches
//! through the user API. An account counts as **turned off** when it is
//! deactivated, locked or deleted, or when ZITADEL says it doesn't exist; an
//! answer that isn't clear (an error, a permission problem) turns nobody
//! off, so a ZITADEL fault never signs people out.

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};

#[path = "directory_delete.rs"]
mod delete;
#[path = "directory_emails.rs"]
mod emails;
#[path = "directory_events.rs"]
mod events;
pub use delete::{AccountGone, DeleteFuture};
pub use emails::EmailsFuture;
pub use events::{EventQuery, EventsFuture, IdpEvent};

/// How long a call to the identity server may take.
const TIMEOUT: Duration = Duration::from_secs(10);
/// The signed assertion's lifetime (it is used at once).
const ASSERTION_SECS: u64 = 60;
/// An access token is renewed this long before it expires.
const RENEW_BEFORE: Duration = Duration::from_secs(60);
/// What the service user asks for: ZITADEL's own API.
const SCOPE: &str = "openid urn:zitadel:iam:org:project:id:zitadel:aud";
const JWT_BEARER: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";

pub type LookupFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<String>, String>> + Send + 'a>>;

/// The `AccountDirectory` port.
pub trait AccountDirectory: Send + Sync + 'static {
    /// Which of `subjects` (the identity server's user ids) are turned off.
    /// `Err`: the answer isn't known (the server is down); nobody is.
    fn turned_off<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a>;

    /// Which of `subjects` hold [`crate::SERVER_ADMIN_ROLE`]. `Err`: the
    /// answer isn't known; nobody's flag changes.
    fn server_admins<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a>;

    /// The identity server's events of `query`'s types, oldest first
    /// (slice 3.5). `Err`: not readable now; try again later.
    fn security_events<'a>(&'a self, query: EventQuery<'a>) -> EventsFuture<'a>;

    /// The verified email address of each of `subjects` that has one
    /// (slice 13.4). `Err`: not known now.
    fn emails<'a>(&'a self, subjects: &'a [String]) -> EmailsFuture<'a>;

    /// Deletes `subject`'s account (slice 14.2, the end of their
    /// erasure). `Err`: not known now; try again later.
    fn delete_account<'a>(&'a self, subject: &'a str) -> DeleteFuture<'a>;
}

/// The service user's key file as ZITADEL issues it (JSON, sometimes
/// base64-encoded). Never logged.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyFile {
    key_id: String,
    key: String,
    user_id: String,
}

/// Why a key can't be used (never shows the key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadKey(pub &'static str);

impl std::fmt::Display for BadKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the identity server service key {}", self.0)
    }
}

impl std::error::Error for BadKey {}

/// A service user's signing key.
pub struct ServiceKey {
    key_id: String,
    user_id: String,
    signing: EncodingKey,
}

impl ServiceKey {
    /// Reads ZITADEL's JSON key file (or its base64), with a PKCS#1 RSA key.
    ///
    /// # Errors
    /// [`BadKey`] when it isn't one.
    pub fn parse(text: &str) -> Result<Self, BadKey> {
        let text = text.trim();
        let json = if text.starts_with('{') {
            text.as_bytes().to_vec()
        } else {
            base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(|_| BadKey("is neither JSON nor base64"))?
        };
        let file: KeyFile =
            serde_json::from_slice(&json).map_err(|_| BadKey("is not ZITADEL's key file"))?;
        if !file.key.contains("BEGIN RSA PRIVATE KEY") {
            return Err(BadKey("is not a PKCS#1 RSA private key"));
        }
        let body: String = file
            .key
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .map(str::trim)
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(body)
            .map_err(|_| BadKey("has a malformed PEM body"))?;
        aws_lc_rs::signature::RsaKeyPair::from_der(&der)
            .map_err(|_| BadKey("is not a valid RSA key"))?;
        if file.key_id.is_empty() || file.user_id.is_empty() {
            return Err(BadKey("has no key or user id"));
        }
        Ok(Self {
            key_id: file.key_id,
            user_id: file.user_id,
            signing: EncodingKey::from_rsa_der(&der),
        })
    }

    /// The service user's id at the identity server.
    #[must_use]
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    /// A signed assertion for `audience` (the issuer), valid briefly.
    fn assertion(&self, audience: &str) -> Result<String, String> {
        #[derive(Serialize)]
        struct Claims<'a> {
            iss: &'a str,
            sub: &'a str,
            aud: &'a str,
            iat: u64,
            exp: u64,
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs();
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.key_id.clone());
        jsonwebtoken::encode(
            &header,
            &Claims {
                iss: &self.user_id,
                sub: &self.user_id,
                aud: audience,
                iat: now,
                exp: now + ASSERTION_SECS,
            },
            &self.signing,
        )
        .map_err(|e| format!("signing the assertion: {e}"))
    }
}

/// `application/x-www-form-urlencoded` for one value.
fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(b));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Deserialize)]
struct ListUsersAnswer {
    #[serde(default)]
    result: Vec<User>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    user_id: String,
    #[serde(default)]
    state: String,
}

/// States in which a person can't sign in any more.
const OFF_STATES: [&str; 3] = [
    "USER_STATE_INACTIVE",
    "USER_STATE_LOCKED",
    "USER_STATE_DELETED",
];

/// ZITADEL, read through its user API by kizuna's service user.
pub struct ZitadelDirectory {
    issuer: String,
    key: ServiceKey,
    http: reqwest::Client,
    token: Mutex<Option<(String, Instant)>>,
}

impl ZitadelDirectory {
    #[must_use]
    pub fn new(issuer: &str, key: ServiceKey, http: reqwest::Client) -> Self {
        Self {
            issuer: issuer.trim_end_matches('/').to_owned(),
            key,
            http,
            token: Mutex::new(None),
        }
    }

    /// The token may have been revoked: get a new one next time.
    fn forget_token(&self) {
        if let Ok(mut slot) = self.token.lock() {
            *slot = None;
        }
    }

    fn cached_token(&self) -> Option<String> {
        let slot = self.token.lock().ok()?;
        slot.as_ref()
            .filter(|(_, until)| Instant::now() + RENEW_BEFORE < *until)
            .map(|(token, _)| token.clone())
    }

    async fn access_token(&self) -> Result<String, String> {
        if let Some(token) = self.cached_token() {
            return Ok(token);
        }
        let body = format!(
            "grant_type={}&scope={}&assertion={}",
            form_encode(JWT_BEARER),
            form_encode(SCOPE),
            form_encode(&self.key.assertion(&self.issuer)?),
        );
        let answer = self
            .http
            .post(format!("{}/oauth/v2/token", self.issuer))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("token request: {e}"))?;
        let status = answer.status();
        if !status.is_success() {
            return Err(format!("token request: HTTP {status}"));
        }
        let token: TokenAnswer = answer
            .json()
            .await
            .map_err(|e| format!("token answer: {e}"))?;
        let lifetime = Duration::from_secs(token.expires_in.unwrap_or(300));
        if let Ok(mut slot) = self.token.lock() {
            *slot = Some((token.access_token.clone(), Instant::now() + lifetime));
        }
        Ok(token.access_token)
    }

    /// A user API call (Connect protocol, JSON). `Ok(None)`: not found.
    async fn call(
        &self,
        method: &str,
        body: &serde_json::Value,
    ) -> Result<Option<serde_json::Value>, String> {
        self.call_in("zitadel.user.v2.UserService", method, body)
            .await
    }

    /// A call to `service` (Connect protocol, JSON). `Ok(None)`: not found.
    async fn call_in(
        &self,
        service: &str,
        method: &str,
        body: &serde_json::Value,
    ) -> Result<Option<serde_json::Value>, String> {
        let token = self.access_token().await?;
        let answer = self
            .http
            .post(format!("{}/{service}/{method}", self.issuer))
            .bearer_auth(token)
            .header("connect-protocol-version", "1")
            .json(body)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("{method}: {e}"))?;
        let status = answer.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED {
            self.forget_token();
        }
        if !status.is_success() {
            return Err(format!("{method}: HTTP {status}"));
        }
        answer
            .json()
            .await
            .map(Some)
            .map_err(|e| format!("{method} answer: {e}"))
    }

    async fn lookup(&self, subjects: &[String]) -> Result<Vec<String>, String> {
        let limit = u32::try_from(subjects.len()).unwrap_or(u32::MAX);
        let listed = self
            .call(
                "ListUsers",
                &serde_json::json!({
                    "query": { "limit": limit },
                    "queries": [{ "inUserIdsQuery": { "userIds": subjects } }],
                }),
            )
            .await?
            .ok_or("ListUsers: not found")?;
        let listed: ListUsersAnswer =
            serde_json::from_value(listed).map_err(|e| format!("ListUsers answer: {e}"))?;
        let mut off = Vec::new();
        let mut seen = HashSet::new();
        for user in listed.result {
            if OFF_STATES.contains(&user.state.as_str()) {
                off.push(user.user_id.clone());
            }
            seen.insert(user.user_id);
        }
        // Missing from the list: gone, or hidden from us? Ask one by one;
        // only a clear "not found" counts.
        for missing in subjects.iter().filter(|s| !seen.contains(*s)) {
            let one = self
                .call("GetUserByID", &serde_json::json!({ "userId": missing }))
                .await?;
            match one {
                None => off.push(missing.clone()),
                Some(found) => {
                    let state = found
                        .pointer("/user/state")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default();
                    if OFF_STATES.contains(&state) {
                        off.push(missing.clone());
                    }
                }
            }
        }
        Ok(off)
    }

    /// The active role assignments of [`crate::SERVER_ADMIN_ROLE`] among
    /// `subjects` (the role exists in kizuna's project only).
    async fn admins(&self, subjects: &[String]) -> Result<Vec<String>, String> {
        let limit = u32::try_from(subjects.len()).unwrap_or(u32::MAX);
        let listed = self
            .call_in(
                "zitadel.authorization.v2.AuthorizationService",
                "ListAuthorizations",
                &serde_json::json!({
                    "pagination": { "limit": limit },
                    "filters": [
                        { "inUserIds": { "ids": subjects } },
                        { "roleKey": { "key": crate::SERVER_ADMIN_ROLE, "method": "TEXT_FILTER_METHOD_EQUALS" } },
                    ],
                }),
            )
            .await?
            .ok_or("ListAuthorizations: not found")?;
        let listed: ListAuthorizationsAnswer = serde_json::from_value(listed)
            .map_err(|e| format!("ListAuthorizations answer: {e}"))?;
        let mut admins: Vec<String> = listed
            .authorizations
            .into_iter()
            .filter(|a| a.state == "STATE_ACTIVE")
            .filter(|a| a.roles.iter().any(|r| r.key == crate::SERVER_ADMIN_ROLE))
            .map(|a| a.user.id)
            .filter(|id| subjects.contains(id))
            .collect();
        admins.sort();
        admins.dedup();
        Ok(admins)
    }
}

impl AccountDirectory for ZitadelDirectory {
    fn turned_off<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a> {
        Box::pin(self.lookup(subjects))
    }

    fn server_admins<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a> {
        Box::pin(self.admins(subjects))
    }

    fn security_events<'a>(&'a self, query: EventQuery<'a>) -> EventsFuture<'a> {
        Box::pin(self.events(query))
    }

    fn emails<'a>(&'a self, subjects: &'a [String]) -> EmailsFuture<'a> {
        Box::pin(self.addresses(subjects))
    }

    fn delete_account<'a>(&'a self, subject: &'a str) -> DeleteFuture<'a> {
        Box::pin(self.delete_user(subject))
    }
}

#[derive(Deserialize)]
struct ListAuthorizationsAnswer {
    #[serde(default)]
    authorizations: Vec<AuthorizationAnswer>,
}

#[derive(Deserialize)]
struct AuthorizationAnswer {
    #[serde(default)]
    state: String,
    user: AuthorizedUser,
    #[serde(default)]
    roles: Vec<AuthorizedRole>,
}

#[derive(Deserialize)]
struct AuthorizedUser {
    id: String,
}

#[derive(Deserialize)]
struct AuthorizedRole {
    key: String,
}

/// A directory where accounts are turned off, and made server admins, by
/// hand (tests).
#[derive(Default)]
pub struct FakeDirectory {
    off: Mutex<HashSet<String>>,
    admins: Mutex<HashSet<String>>,
    down: Mutex<bool>,
    asked: Mutex<Vec<String>>,
    events: events::FakeEvents,
    emails: emails::FakeEmails,
    deletions: delete::FakeDeletions,
}

impl FakeDirectory {
    /// Turns `subject`'s account off.
    pub fn turn_off(&self, subject: &str) {
        if let Ok(mut off) = self.off.lock() {
            off.insert(subject.to_owned());
        }
    }

    /// Gives `subject` the server admin role, or takes it away.
    pub fn set_admin(&self, subject: &str, admin: bool) {
        if let Ok(mut admins) = self.admins.lock() {
            if admin {
                admins.insert(subject.to_owned());
            } else {
                admins.remove(subject);
            }
        }
    }

    /// Makes every lookup fail (the identity server is down).
    pub fn set_down(&self, down: bool) {
        if let Ok(mut d) = self.down.lock() {
            *d = down;
        }
    }

    fn is_down(&self) -> bool {
        self.down.lock().map(|d| *d).unwrap_or(false)
    }

    /// Every subject asked about so far.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }
}

impl AccountDirectory for FakeDirectory {
    fn turned_off<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a> {
        Box::pin(async move {
            if let Ok(mut asked) = self.asked.lock() {
                asked.extend(subjects.iter().cloned());
            }
            if self.is_down() {
                return Err("the fake directory is down".to_owned());
            }
            let off = self.off.lock().map_err(|e| e.to_string())?;
            Ok(subjects
                .iter()
                .filter(|s| off.contains(*s))
                .cloned()
                .collect())
        })
    }

    fn server_admins<'a>(&'a self, subjects: &'a [String]) -> LookupFuture<'a> {
        Box::pin(async move {
            if self.is_down() {
                return Err("the fake directory is down".to_owned());
            }
            let admins = self.admins.lock().map_err(|e| e.to_string())?;
            Ok(subjects
                .iter()
                .filter(|s| admins.contains(*s))
                .cloned()
                .collect())
        })
    }

    fn security_events<'a>(&'a self, query: EventQuery<'a>) -> EventsFuture<'a> {
        Box::pin(async move { self.read_events(query) })
    }

    fn emails<'a>(&'a self, subjects: &'a [String]) -> EmailsFuture<'a> {
        Box::pin(async move { self.read_emails(subjects) })
    }

    fn delete_account<'a>(&'a self, subject: &'a str) -> DeleteFuture<'a> {
        Box::pin(async move { self.delete_one(subject) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DER length at `at`: (length, header bytes).
    fn der_len(d: &[u8], at: usize) -> (usize, usize) {
        let first = d[at];
        if first < 0x80 {
            return (usize::from(first), 1);
        }
        let n = usize::from(first & 0x7f);
        let len = d[at + 1..=at + n]
            .iter()
            .fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
        (len, 1 + n)
    }

    /// A throwaway 2048-bit RSA key, made for this test only, as ZITADEL
    /// writes it (PKCS#1 PEM): aws-lc-rs exports PKCS#8, whose last field
    /// (an OCTET STRING) holds the PKCS#1 key.
    fn test_key_pem() -> String {
        use aws_lc_rs::encoding::{AsDer, Pkcs8V1Der};
        let pair = aws_lc_rs::rsa::KeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048).unwrap();
        let pkcs8: Pkcs8V1Der<'static> = pair.as_der().unwrap();
        let d = pkcs8.as_ref();
        // SEQUENCE { INTEGER version, SEQUENCE algorithm, OCTET STRING key }
        let (_, h) = der_len(d, 1);
        let mut at = 1 + h;
        for _ in 0..2 {
            let (len, h) = der_len(d, at + 1);
            at += 1 + h + len;
        }
        assert_eq!(d[at], 0x04, "the OCTET STRING");
        let (len, h) = der_len(d, at + 1);
        let der = &d[at + 1 + h..at + 1 + h + len];
        let body = base64::engine::general_purpose::STANDARD.encode(der);
        let lines: Vec<&str> = body
            .as_bytes()
            .chunks(64)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect();
        format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----\n",
            lines.join("\n")
        )
    }

    fn key_file(pem: &str) -> String {
        serde_json::json!({"type": "serviceaccount", "keyId": "k1", "key": pem, "userId": "u1"})
            .to_string()
    }

    #[test]
    fn keys_are_read_as_json_or_base64_and_bad_ones_refused() {
        let json = key_file(&test_key_pem());
        let key = ServiceKey::parse(&json).unwrap();
        assert_eq!(key.user_id(), "u1");
        let b64 = base64::engine::general_purpose::STANDARD.encode(&json);
        assert!(ServiceKey::parse(&b64).is_ok());
        assert!(ServiceKey::parse("not a key").is_err());
        assert!(
            ServiceKey::parse(&key_file(
                "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----"
            ))
            .is_err()
        );
        let err = ServiceKey::parse(&key_file(
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----",
        ))
        .err()
        .unwrap();
        assert!(err.to_string().contains("PKCS#1"), "{err}");
    }

    #[test]
    fn the_assertion_names_the_service_user_and_the_issuer() {
        let key = ServiceKey::parse(&key_file(&test_key_pem())).unwrap();
        let jwt = key.assertion("https://idm.example").unwrap();
        let header = jsonwebtoken::decode_header(&jwt).unwrap();
        assert_eq!(
            (header.alg, header.kid.as_deref()),
            (Algorithm::RS256, Some("k1"))
        );
        let payload = jwt.split('.').nth(1).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(payload)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(claims["iss"], "u1");
        assert_eq!(claims["sub"], "u1");
        assert_eq!(claims["aud"], "https://idm.example");
        assert_eq!(
            claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(),
            ASSERTION_SECS
        );
    }

    #[test]
    fn form_values_are_encoded() {
        assert_eq!(
            form_encode("urn:ietf:params a/b"),
            "urn%3Aietf%3Aparams+a%2Fb"
        );
        assert_eq!(form_encode("abc.DEF-_~"), "abc.DEF-_~");
    }

    #[tokio::test]
    async fn the_fake_directory_turns_off_by_hand_and_can_be_down() {
        let dir = FakeDirectory::default();
        dir.turn_off("b");
        let asked = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(dir.turned_off(&asked).await.unwrap(), vec!["b".to_owned()]);
        dir.set_down(true);
        assert!(dir.turned_off(&asked).await.is_err());
    }
}
