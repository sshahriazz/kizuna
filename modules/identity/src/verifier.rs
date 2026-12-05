//! Checking the ID token the app brings back from the identity server
//! (`TokenVerifier`, ADR 027): [`OidcVerifier`] for ZITADEL, [`FakeVerifier`]
//! for tests and `[auth] fake_auth` (dev only; the config refuses it in prod).
//!
//! The signature is checked against the issuer's published keys (JWKS), kept
//! in memory: fetched on first use, again when a token names a key we don't
//! have (rotation; at most every [`MIN_REFRESH`]) and when the set is older
//! than [`KEYS_MAX_AGE`]. RSA, EC and Ed25519 keys all work, whichever the
//! identity server signs with. Then the claims: issuer, audience (our
//! client), authorized party, expiry, and an issue time no older than
//! [`MAX_TOKEN_AGE`], so an old token found somewhere can't start a session.
//! The nonce is the app's to check: only it knows the one it sent.

use std::future::Future;
use std::pin::Pin;
use std::sync::RwLock;
use std::time::{Duration, Instant};

use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;

/// Who the identity server says signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// `iss`, exactly as in the token.
    pub issuer: String,
    /// `sub`: unique per issuer.
    pub subject: String,
    /// The login name (often an email address): only to propose a @username.
    pub preferred_username: Option<String>,
    /// To prefill the display name.
    pub name: Option<String>,
    /// The project roles the token asserts (ZITADEL's role claims), sorted;
    /// [`crate::SERVER_ADMIN_ROLE`] makes a server admin.
    pub roles: Vec<String>,
}

impl Verified {
    /// Whether the identity server says this person is a server admin.
    #[must_use]
    pub fn is_server_admin(&self) -> bool {
        self.roles.iter().any(|r| r == crate::SERVER_ADMIN_ROLE)
    }
}

/// Why a token was refused, for logs (never shown as is).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// Not a valid ID token for us.
    Invalid(String),
    /// The identity server's keys could not be fetched.
    Unavailable(String),
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(why) => write!(f, "invalid ID token: {why}"),
            Self::Unavailable(why) => write!(f, "identity server unavailable: {why}"),
        }
    }
}

pub type VerifyFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Verified, VerifyError>> + Send + 'a>>;

/// The `TokenVerifier` port.
pub trait TokenVerifier: Send + Sync + 'static {
    /// Checks `id_token` and says who it names.
    fn verify<'a>(&'a self, id_token: &'a str) -> VerifyFuture<'a>;
}

/// The longest an ID token may have been issued before it is exchanged.
pub const MAX_TOKEN_AGE: Duration = Duration::from_secs(10 * 60);
/// Clock difference allowed between us and the identity server.
pub const LEEWAY_SECS: u64 = 60;
/// Unknown keys refetch the set at most this often (a stream of tokens
/// with made-up key ids must not turn into a stream of fetches).
pub const MIN_REFRESH: Duration = Duration::from_secs(30);
/// The set is refetched when older than this, before use.
pub const KEYS_MAX_AGE: Duration = Duration::from_secs(60 * 60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
/// The longest an ID token may be (ZITADEL's are a few KiB).
pub const MAX_TOKEN_BYTES: usize = 16 * 1024;

/// Signature algorithms we accept: asymmetric only (`none` and HMAC never).
const ALGORITHMS: [Algorithm; 9] = [
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
    Algorithm::EdDSA,
];

#[derive(Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    #[serde(default)]
    azp: Option<String>,
    aud: Audience,
    iat: u64,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    given_name: Option<String>,
    #[serde(default)]
    family_name: Option<String>,
    /// Everything else, for the role claims (see [`roles`]).
    #[serde(flatten)]
    other: std::collections::HashMap<String, serde_json::Value>,
}

/// The role keys in ZITADEL's role claims: `urn:zitadel:iam:org:project:roles`
/// and `urn:zitadel:iam:org:project:{project id}:roles`, each a map from role
/// key to the organisations granting it. Sorted, once each.
fn roles(other: &std::collections::HashMap<String, serde_json::Value>) -> Vec<String> {
    let mut roles: Vec<String> = other
        .iter()
        .filter(|(claim, _)| {
            claim
                .strip_prefix("urn:zitadel:iam:org:project:")
                .is_some_and(|rest| rest.ends_with("roles"))
        })
        .filter_map(|(_, value)| value.as_object())
        .flat_map(|granted| granted.keys().cloned())
        .collect();
    roles.sort();
    roles.dedup();
    roles
}

/// `aud`: one client or several (jsonwebtoken checks ours is among them).
#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    Many(Vec<String>),
    One(serde::de::IgnoredAny),
}

impl Audience {
    fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(all) => all.len(),
        }
    }
}

struct Keys {
    set: JwkSet,
    fetched: Option<Instant>,
}

/// ID tokens from an OIDC issuer (ZITADEL), for one client.
pub struct OidcVerifier {
    issuer: String,
    client_id: String,
    http: reqwest::Client,
    keys: RwLock<Keys>,
    /// One fetch at a time; the others wait for it and use its result.
    refresh: tokio::sync::Mutex<()>,
    jwks_uri: tokio::sync::OnceCell<String>,
    min_refresh: Duration,
}

impl OidcVerifier {
    /// For tokens from `issuer` (no trailing `/`) for `client_id`.
    #[must_use]
    pub fn new(issuer: &str, client_id: &str, http: reqwest::Client) -> Self {
        Self {
            issuer: issuer.trim_end_matches('/').to_owned(),
            client_id: client_id.to_owned(),
            http,
            keys: RwLock::new(Keys {
                set: JwkSet { keys: Vec::new() },
                fetched: None,
            }),
            refresh: tokio::sync::Mutex::new(()),
            jwks_uri: tokio::sync::OnceCell::new(),
            min_refresh: MIN_REFRESH,
        }
    }

    /// The same verifier refetching unknown keys at most every `every`
    /// (tests; [`MIN_REFRESH`] otherwise).
    #[must_use]
    pub fn with_min_refresh(mut self, every: Duration) -> Self {
        self.min_refresh = every;
        self
    }

    async fn check(&self, token: &str) -> Result<Verified, VerifyError> {
        let invalid = |why: &str| VerifyError::Invalid(why.to_owned());
        if token.len() > MAX_TOKEN_BYTES {
            return Err(invalid("too long"));
        }
        let header = decode_header(token).map_err(|e| invalid(&format!("header: {e}")))?;
        if !ALGORITHMS.contains(&header.alg) {
            return Err(invalid(&format!("algorithm {:?} not accepted", header.alg)));
        }
        let kid = header.kid.ok_or_else(|| invalid("no key id"))?;
        let key = self.key(&kid, header.alg).await?;

        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.client_id]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = LEEWAY_SECS;
        let claims = decode::<Claims>(token, &key, &validation)
            .map_err(|e| invalid(&format!("{e}")))?
            .claims;

        // OIDC Core §3.1.3.7: with several audiences, `azp` names the client.
        match &claims.azp {
            Some(azp) if azp != &self.client_id => return Err(invalid("azp is another client")),
            None if claims.aud.len() > 1 => return Err(invalid("several audiences and no azp")),
            _ => {}
        }
        let now = jsonwebtoken::get_current_timestamp();
        if claims.iat > now + LEEWAY_SECS {
            return Err(invalid("issued in the future"));
        }
        if claims.iat + MAX_TOKEN_AGE.as_secs() + LEEWAY_SECS < now {
            return Err(invalid("issued too long ago"));
        }
        Ok(Verified {
            roles: roles(&claims.other),
            issuer: claims.iss,
            subject: claims.sub,
            preferred_username: claims.preferred_username,
            name: claims.name.or_else(|| {
                let full = [claims.given_name, claims.family_name]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                (!full.trim().is_empty()).then_some(full)
            }),
        })
    }

    /// The key `kid` for `alg`, refetching the set when needed.
    async fn key(&self, kid: &str, alg: Algorithm) -> Result<DecodingKey, VerifyError> {
        let (found, age) = self.lookup(kid, alg);
        let stale = age.is_none_or(|age| age > KEYS_MAX_AGE);
        let may_refresh = age.is_none_or(|age| age > self.min_refresh);
        if (found.is_none() && may_refresh) || stale {
            let _one = self.refresh.lock().await;
            // Someone else may have just fetched it.
            let (_, age) = self.lookup(kid, alg);
            if age.is_none_or(|age| age > self.min_refresh) {
                match self.fetch().await {
                    Ok(set) => {
                        if let Ok(mut keys) = self.keys.write() {
                            *keys = Keys {
                                set,
                                fetched: Some(Instant::now()),
                            };
                        }
                    }
                    // Old keys still check old tokens; a missing key fails below.
                    Err(err) if found.is_some() => {
                        tracing::warn!(error = %err, "identity server keys not refreshed; using the cached ones");
                    }
                    Err(err) => return Err(err),
                }
            }
        }
        self.lookup(kid, alg)
            .0
            .ok_or_else(|| VerifyError::Invalid("unknown signing key".to_owned()))?
    }

    /// The key from the cached set, and how old the set is.
    fn lookup(
        &self,
        kid: &str,
        alg: Algorithm,
    ) -> (Option<Result<DecodingKey, VerifyError>>, Option<Duration>) {
        let Ok(keys) = self.keys.read() else {
            return (None, None);
        };
        let age = keys.fetched.map(|at| at.elapsed());
        let key = keys.set.find(kid).map(|jwk| {
            // A key published for one algorithm checks only that one.
            if let Some(published) = jwk.common.key_algorithm
                && published.to_string() != format!("{alg:?}")
            {
                return Err(VerifyError::Invalid(format!(
                    "key {kid} is for {published}, the token says {alg:?}"
                )));
            }
            DecodingKey::from_jwk(jwk).map_err(|e| VerifyError::Invalid(format!("key {kid}: {e}")))
        });
        (key, age)
    }

    async fn fetch(&self) -> Result<JwkSet, VerifyError> {
        let unavailable = |why: String| VerifyError::Unavailable(why);
        let uri = self
            .jwks_uri
            .get_or_try_init(|| async {
                let url = format!("{}/.well-known/openid-configuration", self.issuer);
                let discovery: Discovery = self.get_json(&url).await?;
                if discovery.issuer.trim_end_matches('/') != self.issuer {
                    return Err(unavailable(format!(
                        "discovery names issuer {}, not {}",
                        discovery.issuer, self.issuer
                    )));
                }
                Ok(discovery.jwks_uri)
            })
            .await?;
        let set: JwkSet = self.get_json(uri).await?;
        tracing::info!(keys = set.keys.len(), "identity server keys fetched");
        Ok(set)
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, VerifyError> {
        let unavailable = |why: String| VerifyError::Unavailable(why);
        let response = self
            .http
            .get(url)
            .timeout(FETCH_TIMEOUT)
            .send()
            .await
            .map_err(|e| unavailable(format!("GET {url}: {e}")))?;
        if !response.status().is_success() {
            return Err(unavailable(format!(
                "GET {url}: HTTP {}",
                response.status()
            )));
        }
        response
            .json()
            .await
            .map_err(|e| unavailable(format!("GET {url}: {e}")))
    }
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

impl TokenVerifier for OidcVerifier {
    fn verify<'a>(&'a self, id_token: &'a str) -> VerifyFuture<'a> {
        Box::pin(self.check(id_token))
    }
}

/// Accepts `fake:<subject>`, `fake:<subject>:<preferred_username>` or
/// `fake:<subject>:<preferred_username>:<role>,<role>…` (e.g. `kizuna_admin`),
/// as issuer [`FakeVerifier::ISSUER`]; anything else is invalid. Tests and
/// `[auth] fake_auth` only.
pub struct FakeVerifier;

impl FakeVerifier {
    pub const ISSUER: &'static str = "https://fake-identity.invalid";
}

impl TokenVerifier for FakeVerifier {
    fn verify<'a>(&'a self, id_token: &'a str) -> VerifyFuture<'a> {
        Box::pin(async move {
            let mut parts = id_token
                .strip_prefix("fake:")
                .ok_or_else(|| VerifyError::Invalid("not a fake token".to_owned()))?
                .splitn(3, ':');
            let subject = parts
                .next()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| VerifyError::Invalid("no subject".to_owned()))?;
            let preferred = parts.next().filter(|p| !p.is_empty()).map(str::to_owned);
            let mut roles: Vec<String> = parts
                .next()
                .into_iter()
                .flat_map(|r| r.split(','))
                .filter(|r| !r.is_empty())
                .map(str::to_owned)
                .collect();
            roles.sort();
            roles.dedup();
            Ok(Verified {
                issuer: Self::ISSUER.to_owned(),
                subject: subject.to_owned(),
                name: preferred.clone(),
                preferred_username: preferred,
                roles,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_fake_verifier_reads_its_own_tokens_only() {
        let v = FakeVerifier
            .verify("fake:42:Polash@example.com")
            .await
            .unwrap();
        assert_eq!(v.subject, "42");
        assert_eq!(v.preferred_username.as_deref(), Some("Polash@example.com"));
        assert_eq!(
            FakeVerifier
                .verify("fake:7")
                .await
                .unwrap()
                .preferred_username,
            None
        );
        assert!(!v.is_server_admin());
        let admin = FakeVerifier
            .verify("fake:9:ada:kizuna_admin,other")
            .await
            .unwrap();
        assert_eq!(admin.roles, ["kizuna_admin", "other"]);
        assert!(admin.is_server_admin());
        assert!(FakeVerifier.verify("fake:").await.is_err());
        assert!(FakeVerifier.verify("eyJhbGciOi").await.is_err());
    }

    #[test]
    fn roles_come_from_both_zitadel_role_claims() {
        let other: std::collections::HashMap<String, serde_json::Value> = serde_json::from_str(
            r#"{
                "urn:zitadel:iam:org:project:roles": {"kizuna_admin": {"1": "kizuna.example"}},
                "urn:zitadel:iam:org:project:42:roles": {"kizuna_admin": {"1": "x"}, "auditor": {"1": "x"}},
                "urn:zitadel:iam:user:resourceowner:id": "1",
                "email": "a@example.com"
            }"#,
        )
        .unwrap();
        assert_eq!(roles(&other), ["auditor", "kizuna_admin"]);
        assert!(roles(&std::collections::HashMap::new()).is_empty());
    }

    #[tokio::test]
    async fn garbage_and_unsigned_tokens_are_refused_without_fetching() {
        // An unreachable issuer: any fetch would fail as Unavailable.
        let v = OidcVerifier::new("http://127.0.0.1:9", "client", reqwest::Client::new());
        assert!(matches!(
            v.verify("not a jwt").await,
            Err(VerifyError::Invalid(_))
        ));
        // {"alg":"none"} and {"alg":"HS256","kid":"k"}
        let none = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0.";
        let hmac = "eyJhbGciOiJIUzI1NiIsImtpZCI6ImsifQ.eyJzdWIiOiIxIn0.c2ln";
        for token in [none, hmac] {
            assert!(
                matches!(v.verify(token).await, Err(VerifyError::Invalid(_))),
                "{token}"
            );
        }
        let long = "a".repeat(MAX_TOKEN_BYTES + 1);
        assert!(matches!(
            v.verify(&long).await,
            Err(VerifyError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn an_unreachable_issuer_is_unavailable_not_invalid() {
        let v = OidcVerifier::new("http://127.0.0.1:9", "client", reqwest::Client::new());
        // {"alg":"RS256","kid":"k1"}
        let token = "eyJhbGciOiJSUzI1NiIsImtpZCI6ImsxIn0.eyJzdWIiOiIxIn0.c2ln";
        assert!(matches!(
            v.verify(token).await,
            Err(VerifyError::Unavailable(_))
        ));
    }
}
