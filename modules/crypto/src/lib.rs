//! Crypto (ADRs 009, 034; docs/03 §5.9 "Data keys"): envelope encryption
//! of stored content.
//!
//! - Each **data key** (DEK) is AES-256-GCM: one per (workspace, author)
//!   for what people write ([`Owner::Author`], scope 1), one per person
//!   for what they write outside any workspace, their DMs
//!   ([`Owner::Personal`], scope 2), and one per workspace for what the
//!   server writes there, such as system messages ([`Owner::Workspace`],
//!   scope 3). It is kept in `crypto.data_keys`
//!   wrapped by the **KEK** ([`Kek`]), an OpenBao Transit key that never
//!   leaves OpenBao ([`Transit`]).
//! - [`Keys`] hands them out, in two steps around the caller's
//!   transaction so OpenBao is never waited on while a connection is held:
//!   [`Keys::prepare`] (before `BEGIN`) gets an owner's committed key, or
//!   makes and wraps a new one; [`Keys::settle`] (inside) stores a new key
//!   with the first row it protects, so both commit or neither does.
//!   [`Keys::load`] gets many by id with one query and one batch unwrap.
//! - **Erasure** (14.2): [`Keys::destroy_person_in`] destroys a person's
//!   keys in the erasure's transaction, keeping each row as a tombstone,
//!   and marks them erased so no new key is made for them (a key being
//!   stored meanwhile is destroyed with the rest; one stored after is
//!   refused); [`Keys::forget`] drops them from the cache.
//! - Unwrapped keys stay in a bounded cache, wiped from memory when they
//!   leave it, and keep working while OpenBao is unreachable. A key that
//!   isn't cached can't be had then: [`Error::Kek`], never a fallback to
//!   plaintext.
//! - [`DataKey::seal`] encrypts with a fresh random 96-bit nonce and the
//!   caller's associated data (AAD), which binds a ciphertext to its row:
//!   copied anywhere else, it doesn't open. Random nonces keep one key
//!   safe for 2³² ciphertexts, far beyond one author in one workspace.
//!
//! Queries are checked against the schema at compile time (`sqlx::query!`,
//! metadata in `.sqlx/`).

mod destroy;
pub mod kek;
mod metrics;
#[cfg(feature = "testing")]
pub mod testing;
mod transit;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use aes_gcm::aead::{Aead as _, KeyInit as _, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use moka::sync::Cache;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use zeroize::Zeroizing;

pub use kek::{Kek, KekError, Wrapped};
pub use metrics::METRICS;
pub use transit::{TIMEOUT as TRANSIT_TIMEOUT, Transit, TransitConfig};

/// A data key's length in bytes (AES-256).
pub const KEY_LEN: usize = 32;
/// A nonce's length in bytes (96 bits, stored as `*_nonce`).
pub const NONCE_LEN: usize = 12;
/// The nil UUID: "none" in `data_keys_one_active`.
const NONE: Uuid = Uuid::nil();

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The KEK couldn't wrap or unwrap a key (OpenBao unreachable, or it
    /// refused); details for the log.
    Kek(String),
    /// A ciphertext didn't open: another key or AAD, or it was altered.
    Integrity,
    /// The owner's active key has been destroyed (its wrapped key erased,
    /// docs/03 §5.9); nothing more can be sealed with it until a new one
    /// replaces it.
    Destroyed(Uuid),
    /// This person was erased (their keys destroyed, docs/03 §5.9): no new
    /// key is ever made for them.
    Erased(Uuid),
    /// Postgres failed, or the transaction isn't READ COMMITTED; details
    /// for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kek(e) => write!(f, "key encryption key: {e}"),
            Self::Integrity => f.write_str("the ciphertext doesn't open"),
            Self::Destroyed(id) => write!(f, "data key {id} is active but destroyed"),
            Self::Erased(principal) => write!(f, "principal {principal} was erased"),
            Self::Database(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

impl From<KekError> for Error {
    fn from(e: KekError) -> Self {
        Self::Kek(e.0)
    }
}

/// Fills `buf` from the system's CSPRNG (in place, so key bytes are
/// never copied out of a buffer that wipes itself).
pub(crate) fn fill(buf: &mut [u8]) -> Result<(), Error> {
    SystemRandom::new()
        .fill(buf)
        .map_err(|_| Error::Kek("the system's random source failed".into()))
}

/// A fresh random nonce (not secret).
pub(crate) fn nonce() -> Result<[u8; NONCE_LEN], Error> {
    let mut n = [0u8; NONCE_LEN];
    fill(&mut n)?;
    Ok(n)
}

/// A new random data key, in a buffer wiped when dropped.
pub(crate) fn new_key() -> Result<Zeroizing<[u8; KEY_LEN]>, Error> {
    let mut raw = Zeroizing::new([0u8; KEY_LEN]);
    fill(&mut raw[..])?;
    Ok(raw)
}

/// Whose data a key protects (its scope in `crypto.data_keys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    /// What `principal` writes in `workspace` (scope 1).
    Author { workspace: Uuid, principal: Uuid },
    /// What `principal` writes outside any workspace: DMs (scope 2,
    /// slice 9.1). Destroyed with the person (erasure).
    Personal(Uuid),
    /// What the server writes in a workspace: system messages, exports
    /// (scope 3).
    Workspace(Uuid),
}

impl Owner {
    const fn scope(self) -> i16 {
        match self {
            Self::Author { .. } => 1,
            Self::Personal(_) => 2,
            Self::Workspace(_) => 3,
        }
    }

    /// The person whose key this is, if any (never [`Owner::Workspace`]).
    const fn principal(self) -> Option<Uuid> {
        match self {
            Self::Author { principal, .. } | Self::Personal(principal) => Some(principal),
            Self::Workspace(_) => None,
        }
    }

    /// (workspace, principal), the nil UUID for none.
    const fn ids(self) -> (Uuid, Uuid) {
        match self {
            Self::Author {
                workspace,
                principal,
            } => (workspace, principal),
            Self::Personal(principal) => (NONE, principal),
            Self::Workspace(ws) => (ws, NONE),
        }
    }
}

/// An unwrapped data key, ready to use; its key schedule is wiped when the
/// last copy is dropped.
struct Dek(Aes256Gcm);

impl Dek {
    fn new(raw: &[u8]) -> Option<Self> {
        Aes256Gcm::new_from_slice(raw).ok().map(Self)
    }
}

/// A data key and its id (`key_id` next to what it encrypts). Cheap to
/// clone; never prints its key.
#[derive(Clone)]
pub struct DataKey {
    id: Uuid,
    dek: Arc<Dek>,
}

impl std::fmt::Debug for DataKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataKey").field("id", &self.id).finish()
    }
}

/// A ciphertext (with its 16-byte tag) and the nonce it was sealed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    pub ciphertext: Vec<u8>,
    pub nonce: [u8; NONCE_LEN],
}

impl DataKey {
    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// Encrypts `plaintext` bound to `aad` with a fresh random nonce.
    ///
    /// # Errors
    /// The random source failed (nothing is ever sealed without a nonce).
    pub fn seal(&self, plaintext: &[u8], aad: &[u8]) -> Result<Sealed, Error> {
        let nonce = nonce()?;
        let ciphertext = self
            .dek
            .0
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| Error::Integrity)?;
        Ok(Sealed { ciphertext, nonce })
    }

    /// Decrypts what [`DataKey::seal`] made with the same `aad`.
    ///
    /// # Errors
    /// [`Error::Integrity`]: another key, nonce or AAD, or altered.
    pub fn open(&self, ciphertext: &[u8], nonce: &[u8], aad: &[u8]) -> Result<Vec<u8>, Error> {
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| Error::Integrity)?;
        self.dek
            .0
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| Error::Integrity)
    }
}

/// How many unwrapped keys are kept, and for how long unused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyCacheConfig {
    /// Keys kept (least recently used go first). An unwrapped key and its
    /// AES key schedule take well under 1 KiB.
    pub capacity: u64,
    /// A key unused this long leaves the cache (and memory).
    pub idle: Duration,
    /// How long "this owner's active key is that one" is trusted before it
    /// is read again (rotation and erasure, later, change it).
    pub active_for: Duration,
}

impl Default for KeyCacheConfig {
    fn default() -> Self {
        Self {
            capacity: 20_000,
            idle: Duration::from_secs(3_600),
            active_for: Duration::from_secs(600),
        }
    }
}

/// An owner's key between [`Keys::prepare`] and [`Keys::settle`]. Never
/// prints its key.
pub enum Prepared {
    /// The owner's committed key.
    Ready(DataKey),
    /// A new key, wrapped, not stored yet.
    New {
        owner: Owner,
        key: DataKey,
        wrapped: Wrapped,
    },
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ready(key) => f.debug_tuple("Ready").field(key).finish(),
            Self::New { owner, key, .. } => f
                .debug_struct("New")
                .field("owner", owner)
                .field("key", key)
                .finish_non_exhaustive(),
        }
    }
}

/// Refuses a transaction that isn't READ COMMITTED ([`Keys::settle`]).
async fn read_committed_only(conn: &mut PgConnection) -> Result<(), Error> {
    let level = sqlx::query_scalar!("SELECT current_setting('transaction_isolation')")
        .fetch_one(&mut *conn)
        .await?
        .unwrap_or_default();
    if level == "read committed" {
        Ok(())
    } else {
        Err(Error::Database(format!(
            "data keys are made under READ COMMITTED, not {level}"
        )))
    }
}

/// Data keys: made, stored wrapped, unwrapped and cached. Cheap to clone.
#[derive(Clone)]
pub struct Keys {
    pool: PgPool,
    kek: Arc<dyn Kek>,
    /// Unwrapped keys by id.
    deks: Cache<Uuid, Arc<Dek>>,
    /// Each owner's active key, once read from a committed row.
    active: Cache<Owner, Uuid>,
}

impl Keys {
    #[must_use]
    pub fn new(pool: PgPool, kek: Arc<dyn Kek>, config: KeyCacheConfig) -> Self {
        Self {
            pool,
            kek,
            deks: Cache::builder()
                .max_capacity(config.capacity)
                .time_to_idle(config.idle)
                .build(),
            active: Cache::builder()
                .max_capacity(config.capacity)
                .time_to_live(config.active_for)
                .build(),
        }
    }

    /// Step one, before the caller's transaction begins: `owner`'s key,
    /// ready to settle in it. The committed active key when there is one
    /// (cached, else read with a connection of its own and unwrapped by
    /// the KEK), else a new one, generated and wrapped here. Either way the
    /// KEK is only asked while no connection is held, so OpenBao being slow
    /// or down never ties up the pool.
    ///
    /// # Errors
    /// [`Error::Kek`] when the key isn't cached and OpenBao can't be
    /// reached; [`Error::Destroyed`]; [`Error::Erased`] (a new key for an
    /// erased person); [`Error::Database`].
    pub async fn prepare(&self, owner: Owner) -> Result<Prepared, Error> {
        if let Some(id) = self.active.get(&owner)
            && let Some(dek) = self.deks.get(&id)
        {
            metrics::cache(true);
            return Ok(Prepared::Ready(DataKey { id, dek }));
        }
        metrics::cache(false);
        if let Some(key) = self.read_committed(owner).await? {
            return Ok(Prepared::Ready(key));
        }
        // No key yet: never a new one for an erased person (checked again,
        // under the lock, when it is stored).
        if let Some(principal) = owner.principal()
            && destroy::erased(&self.pool, principal).await?
        {
            return Err(Error::Erased(principal));
        }
        let raw = new_key()?;
        let dek = Arc::new(Dek::new(&raw[..]).ok_or(Error::Integrity)?);
        let wrapped = self.kek.wrap(&raw[..]).await?;
        Ok(Prepared::New {
            owner,
            key: DataKey {
                id: Uuid::now_v7(),
                dek,
            },
            wrapped,
        })
    }

    /// Step two, inside the caller's transaction (`conn`): the key to seal
    /// with. A ready key is used as is. A new one is inserted (`ON CONFLICT
    /// DO NOTHING`), so it commits with the first row it protects or not at
    /// all; if another transaction made the owner's key first, that one is
    /// used instead (read in a new statement).
    ///
    /// **READ COMMITTED required** (Postgres's default, and the server's):
    /// the insert waits for a racing transaction, and only then can a new
    /// statement see its committed key. Checked when a new key is stored.
    /// (docs/03 §5.9 has the loser roll back and retry; under READ
    /// COMMITTED reading the winner's key is equivalent and cheaper.)
    ///
    /// A new key counts as the owner's active key (cached so) only once
    /// [`Keys::prepare`] reads it committed, so a rollback can never leave
    /// a key in use that wasn't stored. A key lost to another node's is
    /// unwrapped here, the one time the KEK may be asked inside a
    /// transaction (two nodes making the same owner's first key at once).
    ///
    /// A person's new key is stored only under their erasure lock, shared
    /// (held until the caller's transaction ends), and never once they are
    /// erased: an erasure waits for keys being stored and destroys them
    /// too, and a key stored after it is refused ([`Error::Erased`]).
    ///
    /// # Errors
    /// [`Error::Database`] (the isolation level included);
    /// [`Error::Destroyed`]; [`Error::Erased`]; [`Error::Kek`] in the race
    /// above.
    pub async fn settle(
        &self,
        conn: &mut PgConnection,
        prepared: Prepared,
    ) -> Result<DataKey, Error> {
        let (owner, key, wrapped) = match prepared {
            Prepared::Ready(key) => return Ok(key),
            Prepared::New {
                owner,
                key,
                wrapped,
            } => (owner, key, wrapped),
        };
        read_committed_only(&mut *conn).await?;
        if let Some(principal) = owner.principal() {
            destroy::lock_shared(&mut *conn, principal).await?;
            if destroy::erased(&mut *conn, principal).await? {
                return Err(Error::Erased(principal));
            }
        }
        let (workspace, principal) = owner.ids();
        let inserted = sqlx::query_scalar!(
            "INSERT INTO crypto.data_keys
               (id, scope, workspace_id, principal_id, wrapped_dek, kek_name, kek_version)
             VALUES ($1, $2, nullif($3, '00000000-0000-0000-0000-000000000000'::uuid),
                     nullif($4, '00000000-0000-0000-0000-000000000000'::uuid), $5, $6, $7)
             ON CONFLICT DO NOTHING
             RETURNING id",
            key.id,
            owner.scope(),
            workspace,
            principal,
            wrapped.ciphertext,
            self.kek.name(),
            wrapped.version
        )
        .fetch_optional(&mut *conn)
        .await?;
        if inserted.is_some() {
            metrics::created();
            // By id only: the caller may still roll back.
            self.deks.insert(key.id, Arc::clone(&key.dek));
            return Ok(key);
        }
        // Another transaction made one first and has committed (ours
        // waited for it), or this one made it earlier: a new statement
        // sees it.
        let (workspace, principal) = owner.ids();
        let row = sqlx::query!(
            r#"SELECT id, wrapped_dek FROM crypto.data_keys
               WHERE scope = $1
                 AND COALESCE(workspace_id, '00000000-0000-0000-0000-000000000000'::uuid) = $2
                 AND COALESCE(principal_id, '00000000-0000-0000-0000-000000000000'::uuid) = $3
                 AND active"#,
            owner.scope(),
            workspace,
            principal
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| Error::Database("lost the race for a data key, and no key won".into()))?;
        let wrapped = row.wrapped_dek.ok_or(Error::Destroyed(row.id))?;
        let dek = self.unwrapped(row.id, wrapped).await?;
        Ok(DataKey { id: row.id, dek })
    }

    /// `owner`'s active key as committed (a connection of its own, outside
    /// any transaction), unwrapped; `None` if it has none. Only here does
    /// a key become the owner's cached active key.
    async fn read_committed(&self, owner: Owner) -> Result<Option<DataKey>, Error> {
        let (workspace, principal) = owner.ids();
        let Some(row) = sqlx::query!(
            r#"SELECT id, wrapped_dek FROM crypto.data_keys
               WHERE scope = $1
                 AND COALESCE(workspace_id, '00000000-0000-0000-0000-000000000000'::uuid) = $2
                 AND COALESCE(principal_id, '00000000-0000-0000-0000-000000000000'::uuid) = $3
                 AND active"#,
            owner.scope(),
            workspace,
            principal
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let wrapped = row.wrapped_dek.ok_or(Error::Destroyed(row.id))?;
        let dek = self.unwrapped(row.id, wrapped).await?;
        self.active.insert(owner, row.id);
        Ok(Some(DataKey { id: row.id, dek }))
    }

    /// Key `id` unwrapped: from the cache, else by the KEK (then cached).
    async fn unwrapped(&self, id: Uuid, wrapped: Vec<u8>) -> Result<Arc<Dek>, Error> {
        if let Some(dek) = self.deks.get(&id) {
            return Ok(dek);
        }
        let mut plain = self.kek.unwrap(&[wrapped]).await?;
        let dek = plain
            .pop()
            .flatten()
            .and_then(|raw| Dek::new(&raw))
            .map(Arc::new)
            .ok_or_else(|| Error::Kek(format!("data key {id} didn't unwrap")))?;
        self.deks.insert(id, Arc::clone(&dek));
        Ok(dek)
    }

    /// The keys `ids` (duplicates once), from the cache, else with one
    /// query and one batch unwrap for the rest. Keys that don't exist, are
    /// destroyed or don't unwrap are left out (logged).
    ///
    /// # Errors
    /// [`Error::Kek`] when some aren't cached and OpenBao can't be
    /// reached; [`Error::Database`].
    pub async fn load(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, DataKey>, Error> {
        let mut out = HashMap::with_capacity(ids.len());
        let mut missing = Vec::new();
        for &id in ids {
            if out.contains_key(&id) || missing.contains(&id) {
                continue;
            }
            match self.deks.get(&id) {
                Some(dek) => {
                    metrics::cache(true);
                    out.insert(id, DataKey { id, dek });
                }
                None => {
                    metrics::cache(false);
                    missing.push(id);
                }
            }
        }
        if missing.is_empty() {
            return Ok(out);
        }
        let rows = sqlx::query!(
            r#"SELECT id, wrapped_dek AS "wrapped_dek!" FROM crypto.data_keys
               WHERE id = ANY($1) AND wrapped_dek IS NOT NULL"#,
            &missing
        )
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(out);
        }
        let (found, wrapped): (Vec<Uuid>, Vec<Vec<u8>>) =
            rows.into_iter().map(|r| (r.id, r.wrapped_dek)).unzip();
        let plain = self.kek.unwrap(&wrapped).await?;
        for (id, raw) in found.into_iter().zip(plain) {
            match raw.and_then(|raw| Dek::new(&raw)) {
                Some(dek) => {
                    let dek = Arc::new(dek);
                    self.deks.insert(id, Arc::clone(&dek));
                    out.insert(id, DataKey { id, dek });
                }
                None => tracing::error!(key = %id, "a data key didn't unwrap"),
            }
        }
        Ok(out)
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "crypto._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("crypto");
    migrator
}

/// Creates or updates the `crypto` schema. Run as the schema's owner
/// (`kizuna_migrator`); safe to run again, and from two places at once.
///
/// # Errors
/// A migration failed, or an applied one was changed since.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}

/// This build's migrations the database hasn't applied (empty when up to
/// date), for readiness.
///
/// # Errors
/// The database can't be read (other than the table not existing yet).
pub async fn pending_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let applied: Vec<i64> =
        match sqlx::query_scalar!("SELECT version FROM crypto._sqlx_migrations WHERE success")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> DataKey {
        let raw = new_key().unwrap();
        DataKey {
            id: Uuid::now_v7(),
            dek: Arc::new(Dek::new(&raw[..]).unwrap()),
        }
    }

    #[test]
    fn sealed_text_opens_only_with_its_key_nonce_and_aad() {
        let k = key();
        let a = k.seal(b"hello", b"row 1").unwrap();
        let b = k.seal(b"hello", b"row 1").unwrap();
        assert_ne!(a.nonce, b.nonce, "a fresh nonce every time");
        assert_ne!(a.ciphertext, b"hello".to_vec());
        assert_eq!(a.ciphertext.len(), 5 + 16, "with its tag");
        assert_eq!(k.open(&a.ciphertext, &a.nonce, b"row 1").unwrap(), b"hello");
        assert_eq!(
            k.open(&a.ciphertext, &a.nonce, b"row 2"),
            Err(Error::Integrity)
        );
        assert_eq!(
            k.open(&a.ciphertext, &b.nonce, b"row 1"),
            Err(Error::Integrity)
        );
        assert_eq!(
            key().open(&a.ciphertext, &a.nonce, b"row 1"),
            Err(Error::Integrity)
        );
        assert_eq!(
            k.open(&a.ciphertext, &[0; 4], b"row 1"),
            Err(Error::Integrity)
        );
        let mut altered = a.ciphertext.clone();
        altered[0] ^= 1;
        assert_eq!(k.open(&altered, &a.nonce, b"row 1"), Err(Error::Integrity));
    }

    #[test]
    fn a_key_never_prints() {
        let k = key();
        assert_eq!(format!("{k:?}"), format!("DataKey {{ id: {} }}", k.id()));
    }
}
