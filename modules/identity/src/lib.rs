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
//! - Sessions and devices (slice 3.3): [`Identity::fetch_sessions`] and
//!   [`Identity::revoke`] for the gateway's `identity.*` commands; every
//!   session that ends is told to the [`SessionListener`] (the gateway, which
//!   signs its connections out within a second), and so is every new one.
//! - [`Identity::recheck`] (every minute, from the app): accounts turned off
//!   at the identity server lose their sessions within 10 minutes
//!   ([`directory`]).
//! - Tables live in the schema `identity`, created by [`migrate`] (run by
//!   `kizuna migrate` as the schema owner, never by the serving process).

pub mod directory;
mod emails;
pub mod http;
mod idp_events;
pub mod places;
pub mod store;
pub mod token;
pub mod verifier;

use std::sync::{Arc, OnceLock};

use kizuna_contract_identity::sessions::Session;
use kizuna_contract_identity::{ErrorCode, SCHEMA_VERSION, SignInConfig};
use sqlx::PgPool;
use uuid::Uuid;

pub use directory::{
    AccountDirectory, AccountGone, DeleteFuture, EmailsFuture, EventQuery, FakeDirectory, IdpEvent,
    ServiceKey, ZitadelDirectory,
};
pub use places::{FakePlaces, PlaceFinder};
pub use store::{Ended, Found, NewSession, Ranks, Resolved, RevokeTarget, SessionEnd, Store};
pub use verifier::{FakeVerifier, OidcVerifier, TokenVerifier, Verified, VerifyError};

/// The identity server's project role that makes a server admin (made by
/// `deploy/dokploy/scripts/zitadel-configure.sh`). Server admins may create
/// workspaces when `[directory] workspace_creation` is "admins".
pub const SERVER_ADMIN_ROLE: &str = "kizuna_admin";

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

/// Hears about sessions starting and ending (the gateway: it pushes
/// events, and closes a revoked session's connections).
pub trait SessionListener: Send + Sync + 'static {
    /// `principal` signed in somewhere new (`new_device`: from a device
    /// kizuna hadn't seen for them).
    fn opened(&self, principal: Uuid, session: &Session, new_device: bool);
    /// These sessions ended, for `why`.
    fn ended(&self, sessions: &[Ended], why: SessionEnd);
}

/// An account is re-checked when its last check is older than this
/// (`recheck` runs every minute: within 10 minutes in all).
pub const RECHECK_AFTER_MINUTES: i32 = 9;
/// Accounts asked about in one call to the identity server.
const RECHECK_BATCH: i64 = 100;
/// Batches per `recheck` run (100 × 50 accounts a minute).
const RECHECK_MAX_BATCHES: usize = 50;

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
    listener: OnceLock<Arc<dyn SessionListener>>,
    directory: OnceLock<Arc<dyn AccountDirectory>>,
    places: OnceLock<Arc<dyn places::PlaceFinder>>,
}

impl Identity {
    #[must_use]
    pub fn new(pool: PgPool, verifier: Arc<dyn TokenVerifier>, settings: Settings) -> Self {
        Self(Arc::new(Inner {
            store: Store::new(pool),
            verifier,
            settings,
            limits: http::Limits::default(),
            listener: OnceLock::new(),
            directory: OnceLock::new(),
            places: OnceLock::new(),
        }))
    }

    /// Tells `listener` about every session from now on (once, at start).
    pub fn listen(&self, listener: Arc<dyn SessionListener>) {
        if self.0.listener.set(listener).is_err() {
            tracing::warn!("identity: a session listener was already set");
        }
    }

    /// Re-checks accounts at `directory` (once, at start).
    pub fn recheck_with(&self, directory: Arc<dyn AccountDirectory>) {
        if self.0.directory.set(directory).is_err() {
            tracing::warn!("identity: an account directory was already set");
        }
    }

    fn ended(&self, ended: &[Ended], why: SessionEnd) {
        if ended.is_empty() {
            return;
        }
        if let Some(listener) = self.0.listener.get() {
            listener.ended(ended, why);
        }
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
        self.exchange_from(id_token, device, None).await
    }

    /// As [`Identity::exchange`], from `ip` (the session's place, slice
    /// 3.7).
    ///
    /// # Errors
    /// `InvalidToken`, `AccountDisabled`, `Unavailable`.
    pub async fn exchange_from(
        &self,
        id_token: &str,
        device: &kizuna_contract_identity::DeviceInfo,
        ip: Option<std::net::IpAddr>,
    ) -> Result<NewSession, Error> {
        let who = self.0.verifier.verify(id_token).await?;
        let place = ip.and_then(|ip| self.place_of(ip)).flatten();
        let new = self.0.store.sign_in(&who, device, place.as_deref()).await?;
        if let Some(listener) = self.0.listener.get()
            && let Ok(principal) = Uuid::parse_str(&new.principal.id)
        {
            match self.0.store.sessions(principal).await {
                Ok(all) => {
                    if let Some(row) = all
                        .iter()
                        .find(|s| s.id.as_slice() == new.session_id.as_bytes())
                    {
                        listener.opened(principal, row, new.new_device);
                    }
                }
                // Signed in all the same; the other devices see it on their next fetch.
                Err(err) => tracing::warn!(error = %err, "new session not announced"),
            }
        }
        Ok(new)
    }

    /// Ends `session_id` (signing out on that device).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn sign_out(&self, session_id: Uuid) -> Result<(), Error> {
        if let Some(ended) = self.0.store.sign_out(session_id).await? {
            self.ended(&[ended], SessionEnd::Revoked);
        }
        Ok(())
    }

    /// `principal`'s active sessions, `current` first and marked.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn fetch_sessions(
        &self,
        principal: Uuid,
        current: Uuid,
    ) -> Result<Vec<Session>, Error> {
        let mut all = self.0.store.sessions(principal).await?;
        for s in &mut all {
            s.is_current = s.id.as_slice() == current.as_bytes();
        }
        all.sort_by_key(|s| !s.is_current); // stable: the rest stay most recent first
        Ok(all)
    }

    /// Signs out `principal`'s `target` sessions (`current` asks); how many
    /// were still active. Their connections are closed at once.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn revoke(
        &self,
        principal: Uuid,
        current: Uuid,
        target: RevokeTarget,
    ) -> Result<u32, Error> {
        let ids = self.0.store.revoke(principal, current, target).await?;
        Ok(self.revoked(principal, ids))
    }

    /// `principal`'s sessions `ids` were revoked by their owner (and that
    /// committed: [`Store::revoke_in`]): their connections are closed at
    /// once. How many.
    pub fn revoked(&self, principal: Uuid, ids: Vec<Uuid>) -> u32 {
        let ended: Vec<Ended> = ids
            .into_iter()
            .map(|session_id| Ended {
                principal_id: principal,
                session_id,
            })
            .collect();
        self.ended(&ended, SessionEnd::Revoked);
        if !ended.is_empty() {
            tracing::info!(%principal, sessions = ended.len(), "sessions revoked by their owner");
        }
        u32::try_from(ended.len()).unwrap_or(u32::MAX)
    }

    /// One pass of the account re-check: accounts not checked for
    /// [`RECHECK_AFTER_MINUTES`] are asked about; those turned off at the
    /// identity server lose every session. Returns the sessions ended. When
    /// the identity server can't answer, nothing changes (they are asked
    /// again next time).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn recheck(&self) -> Result<usize, Error> {
        let Some(directory) = self.0.directory.get() else {
            return Ok(0);
        };
        let issuer = &self.0.settings.issuer;
        let mut ended_total = 0;
        for _ in 0..RECHECK_MAX_BATCHES {
            let due = self
                .0
                .store
                .due_for_check(issuer, RECHECK_AFTER_MINUTES, RECHECK_BATCH)
                .await?;
            if due.is_empty() {
                break;
            }
            let off = match directory.turned_off(&due).await {
                Ok(off) => off,
                Err(why) => {
                    tracing::warn!(error = %why, accounts = due.len(), "account re-check skipped: the identity server didn't answer");
                    break;
                }
            };
            let still: Vec<String> = due.iter().filter(|s| !off.contains(s)).cloned().collect();
            match directory.server_admins(&still).await {
                Ok(admins) => {
                    self.0
                        .store
                        .set_server_admins(issuer, &still, &admins)
                        .await?;
                }
                // Flags stay as they were; asked again next time.
                Err(why) => {
                    tracing::warn!(error = %why, "server admin re-check skipped: the identity server didn't answer");
                }
            }
            self.0.store.checked(issuer, &still).await?;
            if !off.is_empty() {
                let ended = self.0.store.revoke_accounts(issuer, &off).await?;
                tracing::info!(
                    accounts = off.len(),
                    sessions = ended.len(),
                    "accounts turned off at the identity server: signed out"
                );
                self.ended(&ended, SessionEnd::AccountDisabled);
                ended_total += ended.len();
            }
            if due.len() < usize::try_from(RECHECK_BATCH).unwrap_or(usize::MAX) {
                break;
            }
        }
        Ok(ended_total)
    }

    /// Whether `principal` is a server admin: their token said so at sign-in,
    /// or the re-check found the role since (within 10 minutes of a change
    /// at the identity server).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn is_server_admin(&self, principal: Uuid) -> Result<bool, Error> {
        self.0
            .store
            .is_server_admin(&self.0.settings.issuer, principal)
            .await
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
