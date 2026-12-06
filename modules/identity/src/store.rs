//! The identity tables (docs/03 §5.2): people, their sign-in identities,
//! devices and sessions. Every query is parameterised and checked against
//! the schema at compile time (`sqlx::query!`, with the metadata in the
//! workspace's `.sqlx/`; `cargo xtask sqlx-prepare` refreshes it); times
//! come from the database's clock.

use kizuna_contract_identity::profiles::Profile;
use kizuna_contract_identity::sessions::{Platform, Session};
use kizuna_contract_identity::{
    DeviceInfo, Principal, check_username, propose_username, with_suffix,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::Error;
use crate::token;
use crate::verifier::Verified;

#[path = "store_find.rs"]
mod find;
pub use find::Found;

/// A session lasts this long after it was last used…
pub const IDLE_DAYS: i32 = 90;
/// …and never longer than this from sign-in (owner decision 2026-12-05).
pub const ABSOLUTE_DAYS: i32 = 365;
/// `last_seen_at` is written at most this often per session.
const SEEN_EVERY_MINUTES: i32 = 60;
/// Numbered usernames tried before giving up (polash2 … polash99).
const MAX_SUFFIX: u32 = 99;
const MAX_DISPLAY_NAME: usize = 64;
const MAX_DEVICE_NAME: usize = 64;
const MAX_APP_VERSION: usize = 64;

/// Why a session token no longer works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// Not ours, or deleted.
    Unknown,
    Expired,
    Revoked,
    /// The person is suspended or being erased.
    AccountDisabled,
}

/// A live session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub session_id: Uuid,
    pub principal_id: Uuid,
    pub device_id: Uuid,
}

/// A new session for someone who just signed in.
#[derive(Debug, Clone)]
pub struct NewSession {
    /// Secret: goes to the app once, never stored or logged.
    pub token: String,
    pub session_id: Uuid,
    pub device_id: Uuid,
    pub principal: Principal,
    pub created: bool,
}

/// Which sessions a person signs out (`identity.revoke_session`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeTarget {
    One(Uuid),
    /// Every session but the one asking.
    AllOthers,
}

/// A session that just ended, and whose it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    pub principal_id: Uuid,
    pub session_id: Uuid,
}

#[derive(Clone)]
pub struct Store {
    pool: PgPool,
}

fn db(err: sqlx::Error) -> Error {
    Error::Unavailable(format!("database: {err}"))
}

fn clip(text: &str, max: usize) -> String {
    text.trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Store {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Signs `who` in from `device`: finds or creates the person, the device
    /// and a new session.
    ///
    /// # Errors
    /// `AccountDisabled`, or `Unavailable` when the database fails.
    pub async fn sign_in(&self, who: &Verified, device: &DeviceInfo) -> Result<NewSession, Error> {
        let (principal_id, created) = self.find_or_create(who).await?;
        let principal = self.principal(principal_id).await?.ok_or_else(|| {
            Error::Unavailable("the principal vanished during sign-in".to_owned())
        })?;
        let device_id = self.device(principal_id, device).await?;
        let (token, hash) = token::issue()
            .map_err(|_| Error::Unavailable("no randomness for a session token".to_owned()))?;
        let session_id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO identity.sessions
               (id, principal_id, device_id, token_hash, idle_expires_at, absolute_expires_at,
                idp_issuer, idp_subject)
             VALUES ($1, $2, $3, $4, now() + make_interval(days => $5),
                     now() + make_interval(days => $6), $7, $8)",
            session_id,
            principal_id,
            device_id,
            &hash[..],
            IDLE_DAYS,
            ABSOLUTE_DAYS,
            who.issuer,
            who.subject,
        )
        .execute(&self.pool)
        .await
        .map_err(db)?;
        Ok(NewSession {
            token,
            session_id,
            device_id,
            principal,
            created,
        })
    }

    /// The person behind `(issuer, subject)`, created on their first sign-in
    /// in one transaction (docs/03 §5.2). Two first sign-ins at once make one
    /// person: the second finds the first's identity row, rolls back and
    /// uses it. Errs `AccountDisabled` for anyone not active.
    async fn find_or_create(&self, who: &Verified) -> Result<(Uuid, bool), Error> {
        if let Some(id) = self.known(who).await? {
            return Ok((id, false));
        }
        let mut tx = self.pool.begin().await.map_err(db)?;
        let id = Uuid::now_v7();
        let base = propose_username(
            who.preferred_username
                .as_deref()
                .or(who.name.as_deref())
                .unwrap_or("member"),
        );
        let mut username = None;
        let candidates = std::iter::once(base.clone())
            .chain((2..=MAX_SUFFIX).map(|n| with_suffix(&base, n)))
            .filter(|c| check_username(c).is_ok());
        for candidate in candidates {
            // ON CONFLICT: a taken name is skipped without aborting the transaction.
            let inserted = sqlx::query!(
                "INSERT INTO identity.principals (id, kind, username) VALUES ($1, 'human', $2)
                 ON CONFLICT (username) DO NOTHING",
                id,
                candidate,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if inserted.rows_affected() == 1 {
                username = Some(candidate);
                break;
            }
        }
        let Some(username) = username else {
            return Err(Error::Unavailable(format!("no free username near {base}")));
        };
        let display = who
            .name
            .as_deref()
            .map(|n| clip(n, MAX_DISPLAY_NAME))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| username.clone());
        sqlx::query!(
            "INSERT INTO identity.profiles (principal_id, display_name) VALUES ($1, $2)",
            id,
            display,
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let linked = sqlx::query!(
            "INSERT INTO identity.external_identities (issuer, subject, principal_id, server_admin)
             VALUES ($1, $2, $3, $4) ON CONFLICT (issuer, subject) DO NOTHING",
            who.issuer,
            who.subject,
            id,
            who.is_server_admin(),
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if linked.rows_affected() == 1 {
            tx.commit().await.map_err(db)?;
            tracing::info!(principal = %id, "first sign-in: person created");
            return Ok((id, true));
        }
        // Another first sign-in of the same person won.
        tx.rollback().await.map_err(db)?;
        let id = self.known(who).await?.ok_or_else(|| {
            Error::Unavailable("identity row neither inserted nor found".to_owned())
        })?;
        Ok((id, false))
    }

    /// The person already linked to `(issuer, subject)`, noting this sign-in
    /// (and whether the token says they are a server admin).
    async fn known(&self, who: &Verified) -> Result<Option<Uuid>, Error> {
        let row = sqlx::query!(
            r#"UPDATE identity.external_identities e
               SET last_login_at = now(), server_admin = $3
               FROM identity.principals p
               WHERE e.issuer = $1 AND e.subject = $2 AND p.id = e.principal_id
               RETURNING e.principal_id AS "principal_id!", p.status AS "status!""#,
            who.issuer,
            who.subject,
            who.is_server_admin(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        let Some(row) = row else { return Ok(None) };
        if row.status != "active" {
            return Err(Error::AccountDisabled);
        }
        Ok(Some(row.principal_id))
    }

    /// The device signing in: the one it names when it is this person's,
    /// else a new one.
    async fn device(&self, principal_id: Uuid, device: &DeviceInfo) -> Result<Uuid, Error> {
        let name = Some(clip(&device.name, MAX_DEVICE_NAME))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Unknown device".to_owned());
        let version = clip(&device.app_version, MAX_APP_VERSION);
        let platform = device.platform.as_str();
        if let Some(id) = device
            .device_id
            .as_deref()
            .and_then(|d| Uuid::parse_str(d).ok())
        {
            let updated = sqlx::query!(
                "UPDATE identity.devices SET name = $3, platform = $4, app_version = $5,
                        last_seen_at = now()
                 WHERE id = $1 AND principal_id = $2",
                id,
                principal_id,
                name,
                platform,
                version,
            )
            .execute(&self.pool)
            .await
            .map_err(db)?;
            if updated.rows_affected() == 1 {
                return Ok(id);
            }
        }
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO identity.devices (id, principal_id, name, platform, app_version)
             VALUES ($1, $2, $3, $4, $5)",
            id,
            principal_id,
            name,
            platform,
            version,
        )
        .execute(&self.pool)
        .await
        .map_err(db)?;
        Ok(id)
    }

    /// The live session for `token`, extending its idle expiry (at most
    /// hourly). `Ok(Err(end))`: why it no longer works.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn resolve(&self, token: &str) -> Result<Result<Resolved, SessionEnd>, Error> {
        if !token::well_formed(token) {
            return Ok(Err(SessionEnd::Unknown));
        }
        let hash = token::hash(token);
        let row = sqlx::query!(
            r#"SELECT s.id, s.principal_id, s.device_id, p.status, s.revoke_reason,
                      s.revoked_at IS NOT NULL AS "revoked!",
                      (s.idle_expires_at <= now() OR s.absolute_expires_at <= now()) AS "expired!",
                      s.last_seen_at < now() - make_interval(mins => $2) AS "seen_long_ago!"
               FROM identity.sessions s JOIN identity.principals p ON p.id = s.principal_id
               WHERE s.token_hash = $1"#,
            &hash[..],
            SEEN_EVERY_MINUTES,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        let Some(row) = row else {
            return Ok(Err(SessionEnd::Unknown));
        };
        if row.revoked {
            // Ended by the re-check: the account was turned off at the identity server.
            if row.revoke_reason.as_deref() == Some("idp_revoked") {
                return Ok(Err(SessionEnd::AccountDisabled));
            }
            return Ok(Err(SessionEnd::Revoked));
        }
        if row.expired {
            return Ok(Err(SessionEnd::Expired));
        }
        if row.status != "active" {
            return Ok(Err(SessionEnd::AccountDisabled));
        }
        let resolved = Resolved {
            session_id: row.id,
            principal_id: row.principal_id,
            device_id: row.device_id,
        };
        if row.seen_long_ago {
            sqlx::query!(
                "WITH s AS (
                   UPDATE identity.sessions SET last_seen_at = now(),
                     idle_expires_at = LEAST(now() + make_interval(days => $2), absolute_expires_at)
                   WHERE id = $1 RETURNING device_id)
                 UPDATE identity.devices SET last_seen_at = now() WHERE id IN (SELECT device_id FROM s)",
                resolved.session_id,
                IDLE_DAYS,
            )
            .execute(&self.pool)
            .await
            .map_err(db)?;
        }
        Ok(Ok(resolved))
    }

    /// The person as they see themselves.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn principal(&self, id: Uuid) -> Result<Option<Principal>, Error> {
        let row = sqlx::query!(
            r#"SELECT p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!", f.display_name
               FROM identity.principals p JOIN identity.profiles f ON f.principal_id = p.id
               WHERE p.id = $1"#,
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        Ok(row.map(|row| Principal {
            id: id.to_string(),
            username: row.username,
            username_confirmed: row.confirmed,
            display_name: row.display_name,
        }))
    }

    /// The profiles of `ids` that exist and aren't erased, in no order
    /// (slice 6.1, `identity.fetch_profiles`; who may see them is the
    /// caller's to check). The username is empty until confirmed.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn profiles(&self, ids: &[Uuid]) -> Result<Vec<Profile>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"SELECT p.id, p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!",
                      f.display_name
               FROM identity.principals p JOIN identity.profiles f ON f.principal_id = p.id
               WHERE p.id = ANY($1) AND p.status <> 'erased'"#,
            ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| Profile {
                principal_id: r.id.as_bytes().to_vec(),
                username: if r.confirmed {
                    r.username
                } else {
                    String::new()
                },
                display_name: r.display_name,
            })
            .collect())
    }

    /// Keeps `username` for good (once, right after the first sign-in).
    ///
    /// # Errors
    /// `UsernameInvalid`, `UsernameTaken`, `UsernameFixed` (already
    /// confirmed), `Unavailable`.
    pub async fn confirm_username(&self, id: Uuid, username: &str) -> Result<Principal, Error> {
        check_username(username).map_err(Error::UsernameInvalid)?;
        let updated = sqlx::query!(
            "UPDATE identity.principals
             SET username = $2, username_confirmed_at = now(), updated_at = now()
             WHERE id = $1 AND username_confirmed_at IS NULL",
            id,
            username,
        )
        .execute(&self.pool)
        .await;
        match updated {
            Ok(done) if done.rows_affected() == 1 => {}
            Ok(_) => return Err(Error::UsernameFixed),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(Error::UsernameTaken);
            }
            Err(e) => return Err(db(e)),
        }
        self.principal(id)
            .await?
            .ok_or_else(|| Error::Unavailable("the principal vanished".to_owned()))
    }

    /// Ends one session (signing out); `None` if it had ended already.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn sign_out(&self, session_id: Uuid) -> Result<Option<Ended>, Error> {
        let row = sqlx::query!(
            "UPDATE identity.sessions SET revoked_at = now(), revoke_reason = 'logout'
             WHERE id = $1 AND revoked_at IS NULL
             RETURNING principal_id",
            session_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        Ok(row.map(|row| Ended {
            principal_id: row.principal_id,
            session_id,
        }))
    }

    /// `principal`'s active sessions, most recently used first, with their
    /// devices. `is_current` is left false (the caller knows which it is).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn sessions(&self, principal: Uuid) -> Result<Vec<Session>, Error> {
        let rows = sqlx::query!(
            r#"SELECT s.id, s.device_id, d.name AS device_name, d.platform, d.app_version,
                      s.place,
                      (extract(epoch FROM s.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM s.last_seen_at) * 1000)::bigint AS "seen_ms!"
               FROM identity.sessions s JOIN identity.devices d ON d.id = s.device_id
               WHERE s.principal_id = $1 AND s.revoked_at IS NULL
                 AND s.idle_expires_at > now() AND s.absolute_expires_at > now()
               ORDER BY s.last_seen_at DESC, s.id DESC"#,
            principal,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|row| Session {
                id: row.id.as_bytes().to_vec(),
                device_id: row.device_id.as_bytes().to_vec(),
                device_name: row.device_name,
                platform: Platform::from_db(&row.platform).into(),
                app_version: row.app_version,
                place: row.place.unwrap_or_default(),
                created_at_ms: row.created_ms,
                last_seen_at_ms: row.seen_ms,
                is_current: false,
            })
            .collect())
    }

    /// Signs out `principal`'s `target` sessions (`current` is the one
    /// asking); returns those that were still active. Someone else's
    /// session is never touched: it counts as already gone.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn revoke(
        &self,
        principal: Uuid,
        current: Uuid,
        target: RevokeTarget,
    ) -> Result<Vec<Uuid>, Error> {
        let mut conn = self.pool.acquire().await.map_err(db)?;
        Self::revoke_in(&mut conn, principal, current, target).await
    }

    /// The same, in the caller's transaction (`conn`; slice 6.3: with the
    /// command's idempotency key). Tell [`crate::Identity::revoked`] once
    /// it commits.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn revoke_in(
        conn: &mut PgConnection,
        principal: Uuid,
        current: Uuid,
        target: RevokeTarget,
    ) -> Result<Vec<Uuid>, Error> {
        let ids = match target {
            RevokeTarget::One(id) => {
                sqlx::query_scalar!(
                    "UPDATE identity.sessions SET revoked_at = now(), revoke_reason = 'user_revoked'
                     WHERE id = $1 AND principal_id = $2 AND revoked_at IS NULL
                     RETURNING id",
                    id,
                    principal,
                )
                .fetch_all(&mut *conn)
                .await
            }
            RevokeTarget::AllOthers => {
                sqlx::query_scalar!(
                    "UPDATE identity.sessions SET revoked_at = now(), revoke_reason = 'user_revoked'
                     WHERE principal_id = $1 AND id <> $2 AND revoked_at IS NULL
                     RETURNING id",
                    principal,
                    current,
                )
                .fetch_all(&mut *conn)
                .await
            }
        };
        ids.map_err(db)
    }

    /// Identity-server accounts (subjects of `issuer`) with a session still
    /// in use that wasn't checked in the last `minutes`; at most `limit`.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn due_for_check(
        &self,
        issuer: &str,
        minutes: i32,
        limit: i64,
    ) -> Result<Vec<String>, Error> {
        sqlx::query_scalar!(
            r#"SELECT DISTINCT idp_subject AS "subject!" FROM identity.sessions
               WHERE idp_issuer = $1 AND revoked_at IS NULL
                 AND idle_expires_at > now() AND absolute_expires_at > now()
                 AND idp_checked_at < now() - make_interval(mins => $2)
               LIMIT $3"#,
            issuer,
            minutes,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)
    }

    /// Notes that `subjects`' accounts were found still active.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn checked(&self, issuer: &str, subjects: &[String]) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE identity.sessions SET idp_checked_at = now()
             WHERE idp_issuer = $1 AND idp_subject = ANY($2) AND revoked_at IS NULL",
            issuer,
            subjects,
        )
        .execute(&self.pool)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Records which of `subjects` (all just checked) the identity server
    /// says are server admins; the rest aren't.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn set_server_admins(
        &self,
        issuer: &str,
        subjects: &[String],
        admins: &[String],
    ) -> Result<(), Error> {
        let changed = sqlx::query_scalar!(
            r#"UPDATE identity.external_identities
               SET server_admin = (subject = ANY($3))
               WHERE issuer = $1 AND subject = ANY($2) AND server_admin <> (subject = ANY($3))
               RETURNING principal_id"#,
            issuer,
            subjects,
            admins,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        for principal in changed {
            tracing::info!(%principal, "server admin role changed at the identity server");
        }
        Ok(())
    }

    /// Whether `principal` is a server admin, as `issuer` last said.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn is_server_admin(&self, issuer: &str, principal: Uuid) -> Result<bool, Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                 SELECT 1 FROM identity.external_identities e
                 JOIN identity.principals p ON p.id = e.principal_id
                 WHERE e.issuer = $1 AND e.principal_id = $2 AND e.server_admin
                   AND p.status = 'active'
               ) AS "admin!""#,
            issuer,
            principal,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db)
    }

    /// Signs out every session of `subjects`' accounts (turned off or
    /// deleted at the identity server); returns them.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn revoke_accounts(
        &self,
        issuer: &str,
        subjects: &[String],
    ) -> Result<Vec<Ended>, Error> {
        let rows = sqlx::query!(
            "UPDATE identity.sessions SET revoked_at = now(), revoke_reason = 'idp_revoked'
             WHERE idp_issuer = $1 AND idp_subject = ANY($2) AND revoked_at IS NULL
             RETURNING principal_id, id",
            issuer,
            subjects,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|row| Ended {
                principal_id: row.principal_id,
                session_id: row.id,
            })
            .collect())
    }
}
