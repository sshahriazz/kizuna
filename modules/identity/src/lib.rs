//! Identity (slice 3.1, ADR 027; docs/03 §5.2): signing in with the
//! identity server, people (principals), their devices and Kizuna's own
//! sessions.
//!
//! - The app signs in at the identity server itself (OIDC code flow with
//!   PKCE) and hands the ID token to [`kizuna_contract_identity::EXCHANGE_PATH`];
//!   a [`TokenVerifier`] checks it, the first sign-in creates the person,
//!   and the answer is an opaque session token of ours (only its SHA-256 is
//!   kept). See [`http`] for the routes.
//! - The gateway turns `Hello.session_token` into a person with
//!   [`Identity::resolve`].
//! - Tables live in the schema `identity`, created by [`migrate`] (run by
//!   `kizuna migrate` as the schema owner, never by the serving process).

pub mod http;
pub mod store;
pub mod token;
pub mod verifier;

use std::sync::Arc;

use kizuna_contract_identity::{ErrorCode, SCHEMA_VERSION, SignInConfig};
use sqlx::PgPool;

pub use store::{NewSession, Resolved, SessionEnd, Store};
pub use verifier::{FakeVerifier, OidcVerifier, TokenVerifier, Verified, VerifyError};

/// What the app asks the identity server for: who signs in, and their
/// profile (name and login name, to propose a @username).
pub const SCOPES: [&str; 2] = ["openid", "profile"];

/// A request that failed; [`Error::code`] is what the app sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidToken(String),
    AccountDisabled,
    Unauthenticated(SessionEnd),
    UsernameInvalid(&'static str),
    UsernameTaken,
    UsernameFixed,
    Invalid(String),
    /// The database or the identity server is down; details for the log.
    Unavailable(String),
}

impl Error {
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidToken(_) => ErrorCode::InvalidToken,
            Self::AccountDisabled => ErrorCode::AccountDisabled,
            Self::Unauthenticated(_) => ErrorCode::Unauthenticated,
            Self::UsernameInvalid(_) => ErrorCode::UsernameInvalid,
            Self::UsernameTaken => ErrorCode::UsernameTaken,
            Self::UsernameFixed => ErrorCode::UsernameFixed,
            Self::Invalid(_) => ErrorCode::Invalid,
            Self::Unavailable(_) => ErrorCode::Unavailable,
        }
    }

    /// Safe to show: never a token, a query or an internal detail.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::InvalidToken(_) => "The sign-in didn't go through. Try signing in again.".into(),
            Self::AccountDisabled => "This account is suspended.".into(),
            Self::Unauthenticated(SessionEnd::Expired) => {
                "Your session expired. Sign in again.".into()
            }
            Self::Unauthenticated(SessionEnd::Revoked) => {
                "You were signed out. Sign in again.".into()
            }
            Self::Unauthenticated(_) => "Sign in first.".into(),
            Self::UsernameInvalid(why) => (*why).into(),
            Self::UsernameTaken => "That username is taken.".into(),
            Self::UsernameFixed => "Your username is already set and can't change.".into(),
            Self::Invalid(why) => format!("The request was malformed: {why}"),
            Self::Unavailable(_) => {
                "Kizuna can't reach a service it needs. Try again in a moment.".into()
            }
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidToken(why) | Self::Invalid(why) | Self::Unavailable(why) => {
                write!(f, "{:?}: {why}", self.code())
            }
            other => write!(f, "{:?}", other.code()),
        }
    }
}

impl From<VerifyError> for Error {
    fn from(err: VerifyError) -> Self {
        match err {
            VerifyError::Invalid(why) => Self::InvalidToken(why),
            VerifyError::Unavailable(why) => Self::Unavailable(why),
        }
    }
}

/// Where the app signs in: the identity server and our public client there.
#[derive(Debug, Clone)]
pub struct Settings {
    pub issuer: String,
    pub client_id: String,
}

/// The identity module. Cheap to clone.
#[derive(Clone)]
pub struct Identity(Arc<Inner>);

struct Inner {
    store: Store,
    verifier: Arc<dyn TokenVerifier>,
    settings: Settings,
    limits: http::Limits,
}

impl Identity {
    #[must_use]
    pub fn new(pool: PgPool, verifier: Arc<dyn TokenVerifier>, settings: Settings) -> Self {
        Self(Arc::new(Inner {
            store: Store::new(pool),
            verifier,
            settings,
            limits: http::Limits::default(),
        }))
    }

    #[must_use]
    pub fn store(&self) -> &Store {
        &self.0.store
    }

    #[must_use]
    pub fn sign_in_config(&self) -> SignInConfig {
        SignInConfig {
            schema: SCHEMA_VERSION,
            issuer: self.0.settings.issuer.clone(),
            client_id: self.0.settings.client_id.clone(),
            scopes: SCOPES.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Checks `id_token` and opens a session for its person on `device`.
    ///
    /// # Errors
    /// `InvalidToken`, `AccountDisabled`, `Unavailable`.
    pub async fn exchange(
        &self,
        id_token: &str,
        device: &kizuna_contract_identity::DeviceInfo,
    ) -> Result<NewSession, Error> {
        let who = self.0.verifier.verify(id_token).await?;
        self.0.store.sign_in(&who, device).await
    }

    /// The live session behind `token`.
    ///
    /// # Errors
    /// `Unauthenticated(why)` for a token that doesn't work (any more),
    /// `AccountDisabled`, `Unavailable`.
    pub async fn resolve(&self, token: &str) -> Result<Resolved, Error> {
        match self.0.store.resolve(token).await? {
            Ok(resolved) => Ok(resolved),
            Err(SessionEnd::AccountDisabled) => Err(Error::AccountDisabled),
            Err(end) => Err(Error::Unauthenticated(end)),
        }
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "identity._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("identity");
    migrator
}

/// Creates or updates the `identity` schema. Run as the schema's owner
/// (`kizuna_migrator`); safe to run again, and from two places at once
/// (an advisory lock serialises them).
///
/// # Errors
/// A migration failed, or an applied one was changed since.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}

/// This build's migrations the database hasn't applied (empty when up to
/// date), for readiness: the serving role can read the table, not change it.
///
/// # Errors
/// The database can't be read (other than the table not existing yet).
pub async fn pending_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let applied: Vec<i64> =
        match sqlx::query_scalar!("SELECT version FROM identity._sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
        {
            Ok(versions) => versions,
            // 42P01 undefined_table, 3F000 invalid_schema_name: nothing applied yet.
            Err(sqlx::Error::Database(e))
                if matches!(e.code().as_deref(), Some("42P01" | "3F000")) =>
            {
                Vec::new()
            }
            Err(e) => return Err(e),
        };
    Ok(migrator()
        .iter()
        .map(|m| m.version)
        .filter(|v| !applied.contains(v))
        .collect())
}
