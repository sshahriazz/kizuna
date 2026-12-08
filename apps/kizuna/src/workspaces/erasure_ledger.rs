//! The erasure ledger's copy in object storage, and its replay (slice
//! 14.2; docs/03 §11.4).
//!
//! - **The copy:** each entry ([`LedgerEntry`]: the keys destroyed, why,
//!   a hash of whose) is written to `erasure-ledger/{id}.json` once the
//!   erasure commits. A point-in-time restore of Postgres can predate an
//!   erasure; this copy doesn't go back with it.
//! - **The replay** ([`replay_erasures`], run by `kizuna migrate`, so
//!   before a restored node serves): every entry of either copy is
//!   applied again: any listed key the database still holds is destroyed,
//!   entries only in object storage are written back to Postgres, and
//!   entries only in Postgres are copied out. Object storage that can't
//!   be read fails the migration: serving keys an erasure destroyed would
//!   be worse than not starting. `kizuna migrate --ledger-dir` replays
//!   from copies fetched into a directory instead ([`replay_from_dir`]:
//!   the restore drill), copying nothing out.
//!
//! Neither copy holds personal data: key ids, and a hash of the person's
//! id ([`subject_ref`]): an HMAC-SHA256 with the server's subject key
//! (`[compliance] subject_key_secret`), so a list of ids doesn't tell
//! whose entry it is; without the key, an unkeyed SHA-256 as before. Each
//! entry says which (`subject_form`).

use std::collections::BTreeMap;
use std::path::Path;

use aws_lc_rs::{digest, hmac};
use bytes::Bytes;
use kizuna_module_compliance::{Compliance, LedgerEntry, SUBJECT_HMAC_SHA256, SUBJECT_SHA256};
use kizuna_module_crypto::Keys;
use kizuna_module_media::Blobs;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// Where the copies are, in the files bucket.
pub const LEDGER_PREFIX: &str = "erasure-ledger";

/// What the subject hash covers before the person's id.
const SUBJECT_LABEL: &[u8] = b"kizuna.erasure.subject.v1\0";

/// The key of the ledger's subject hash (HMAC-SHA256). Never printed.
#[derive(Clone)]
pub struct SubjectKey(hmac::Key);

impl SubjectKey {
    #[must_use]
    pub fn new(secret: &[u8]) -> Self {
        Self(hmac::Key::new(hmac::HMAC_SHA256, secret))
    }
}

impl std::fmt::Debug for SubjectKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SubjectKey([redacted])")
    }
}

/// The ledger's reference to `principal` and how it was made: an
/// HMAC-SHA256 with `key` over a fixed label and their id, or without a
/// key the SHA-256 of the same (no personal data either way; the same
/// person and key always give the same).
#[must_use]
pub fn subject_ref(key: Option<&SubjectKey>, principal: Uuid) -> (Vec<u8>, &'static str) {
    let mut data = SUBJECT_LABEL.to_vec();
    data.extend_from_slice(principal.as_bytes());
    match key {
        Some(SubjectKey(key)) => (
            hmac::sign(key, &data).as_ref().to_vec(),
            SUBJECT_HMAC_SHA256,
        ),
        None => (
            digest::digest(&digest::SHA256, &data).as_ref().to_vec(),
            SUBJECT_SHA256,
        ),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// An entry's object key.
#[must_use]
pub fn object_of(id: Uuid) -> String {
    format!("{LEDGER_PREFIX}/{id}.json")
}

/// An entry as its copy holds it.
#[must_use]
pub fn to_json(e: &LedgerEntry) -> Value {
    json!({
        "id": e.id.to_string(),
        "key_ids": e.key_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
        "reason": e.reason,
        "subject_ref": hex(&e.subject_ref),
        "subject_form": e.subject_form,
        "executed_at_ms": e.executed_at_ms,
    })
}

/// An entry read back from its copy; `None` if it isn't one.
#[must_use]
pub fn from_json(v: &Value) -> Option<LedgerEntry> {
    let uuid = |v: &Value| v.as_str()?.parse::<Uuid>().ok();
    Some(LedgerEntry {
        id: uuid(&v["id"])?,
        key_ids: v["key_ids"]
            .as_array()?
            .iter()
            .map(uuid)
            .collect::<Option<Vec<_>>>()?,
        reason: v["reason"].as_str()?.to_owned(),
        subject_ref: unhex(v["subject_ref"].as_str()?)?,
        // Copies from before the form was recorded were unkeyed.
        subject_form: v["subject_form"]
            .as_str()
            .unwrap_or(SUBJECT_SHA256)
            .to_owned(),
        executed_at_ms: v["executed_at_ms"].as_i64()?,
    })
}

/// Writes `entry`'s copy (again is fine).
///
/// # Errors
/// Object storage failed.
pub async fn mirror(blobs: &Blobs, entry: &LedgerEntry) -> Result<(), String> {
    let body = serde_json::to_vec(&to_json(entry)).map_err(|e| e.to_string())?;
    blobs
        .put_small(&object_of(entry.id), Bytes::from(body))
        .await
        .map_err(|e| e.to_string())
}

/// The entries copied to object storage.
async fn copied(blobs: &Blobs) -> Result<Vec<LedgerEntry>, String> {
    let mut out = Vec::new();
    for key in blobs.list(LEDGER_PREFIX).await.map_err(|e| e.to_string())? {
        let bytes = blobs.get_small(&key).await.map_err(|e| e.to_string())?;
        let entry = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .as_ref()
            .and_then(from_json)
            .ok_or_else(|| format!("{key} isn't a ledger entry"))?;
        out.push(entry);
    }
    Ok(out)
}

/// What a replay did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Replayed {
    /// Entries in either copy.
    pub entries: usize,
    /// Keys the database still held, destroyed now.
    pub destroyed: usize,
    /// Entries only object storage had, written back to Postgres.
    pub restored: usize,
    /// Entries only Postgres had, copied out now.
    pub copied: usize,
}

/// The entries in a directory of copies (`*.json`, in subdirectories
/// too, as `rclone copy` of a bucket prefix leaves them).
///
/// # Errors
/// The directory can't be read, or a copy isn't a ledger entry.
pub fn read_dir(dir: &Path) -> Result<Vec<LedgerEntry>, String> {
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let listed = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for item in listed {
            let path = item.map_err(|e| format!("{}: {e}", d.display()))?.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == "json") {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let entry = serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .as_ref()
                    .and_then(from_json)
                    .ok_or_else(|| format!("{} isn't a ledger entry", path.display()))?;
                out.push(entry);
            }
        }
    }
    Ok(out)
}

/// Replays the erasure ledger (the module docs). `blobs`: the files
/// bucket, `None` where this node has none (Postgres's copy alone).
///
/// # Errors
/// Postgres or object storage failed, or a copy isn't a ledger entry.
pub async fn replay_erasures(pool: &PgPool, blobs: Option<&Blobs>) -> Result<Replayed, String> {
    let elsewhere = match blobs {
        Some(blobs) => copied(blobs).await?,
        None => Vec::new(),
    };
    replay(pool, elsewhere, blobs).await
}

/// Replays the erasure ledger from Postgres and the copies in `dir`
/// (`kizuna migrate --ledger-dir`): read only, nothing is copied out
/// (`Replayed::copied` stays 0).
///
/// # Errors
/// Postgres or the directory failed, or a copy isn't a ledger entry.
pub async fn replay_from_dir(pool: &PgPool, dir: &Path) -> Result<Replayed, String> {
    let elsewhere = read_dir(dir)?;
    replay(pool, elsewhere, None).await
}

/// The replay itself: `elsewhere`, the copies read; `copy_to`, where the
/// entries only Postgres has are copied (`None`: nowhere).
async fn replay(
    pool: &PgPool,
    elsewhere: Vec<LedgerEntry>,
    copy_to: Option<&Blobs>,
) -> Result<Replayed, String> {
    let compliance = Compliance::new(pool.clone());
    let stored = compliance.ledger().await.map_err(|e| e.to_string())?;
    let mut all: BTreeMap<Uuid, LedgerEntry> = BTreeMap::new();
    let in_pg: Vec<Uuid> = stored.iter().map(|e| e.id).collect();
    let in_bucket: Vec<Uuid> = elsewhere.iter().map(|e| e.id).collect();
    for e in stored.into_iter().chain(elsewhere) {
        all.entry(e.id).or_insert(e);
    }
    let keys: Vec<Uuid> = all.values().flat_map(|e| e.key_ids.clone()).collect();
    let mut done = Replayed {
        entries: all.len(),
        ..Replayed::default()
    };
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for e in all.values().filter(|e| !in_pg.contains(&e.id)) {
        Compliance::record_erasure_in(&mut tx, e)
            .await
            .map_err(|e| e.to_string())?;
        done.restored += 1;
    }
    done.destroyed = Keys::destroy_in(&mut tx, &keys)
        .await
        .map_err(|e| e.to_string())?
        .len();
    tx.commit().await.map_err(|e| e.to_string())?;
    if let Some(blobs) = copy_to {
        for e in all.values().filter(|e| !in_bucket.contains(&e.id)) {
            mirror(blobs, e).await?;
            done.copied += 1;
        }
    }
    if done.destroyed > 0 {
        // The old tuples leave the table's pages now (the schema owner
        // runs this; WAL and backups keep them until they expire, §11.4).
        if let Err(e) = sqlx::query("VACUUM crypto.data_keys").execute(pool).await {
            tracing::warn!(error = %e, "crypto.data_keys not vacuumed after the replay");
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_round_trips_through_its_copy() {
        let key = SubjectKey::new(&[7; 32]);
        let (subject, form) = subject_ref(Some(&key), Uuid::now_v7());
        let e = LedgerEntry {
            id: Uuid::now_v7(),
            key_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
            reason: "user_erasure".into(),
            subject_ref: subject,
            subject_form: form.into(),
            executed_at_ms: 1_765_000_000_000,
        };
        assert_eq!(from_json(&to_json(&e)), Some(e.clone()));
        assert_eq!(e.subject_ref.len(), 32);
        assert!(object_of(e.id).starts_with("erasure-ledger/"));
        assert_eq!(from_json(&json!({ "id": "x" })), None);
        // A copy from before the form was recorded reads as unkeyed.
        let mut old = to_json(&e);
        old.as_object_mut().unwrap().remove("subject_form");
        assert_eq!(from_json(&old).unwrap().subject_form, SUBJECT_SHA256);
        assert_eq!(format!("{key:?}"), "SubjectKey([redacted])");
    }

    #[test]
    fn the_subject_hash_is_keyed_when_a_key_is_set() {
        let who = Uuid::now_v7();
        let key = SubjectKey::new(&[7; 32]);
        let (keyed, form) = subject_ref(Some(&key), who);
        assert_eq!(form, SUBJECT_HMAC_SHA256);
        assert_eq!(keyed.len(), 32);
        assert_eq!(subject_ref(Some(&key), who).0, keyed, "the same each time");
        assert_ne!(subject_ref(Some(&key), Uuid::now_v7()).0, keyed);
        assert_ne!(
            subject_ref(Some(&SubjectKey::new(&[8; 32])), who).0,
            keyed,
            "another key, another hash"
        );
        // Without a key: the unkeyed SHA-256, as entries before the key.
        let (plain, form) = subject_ref(None, who);
        assert_eq!(form, SUBJECT_SHA256);
        assert_ne!(plain, keyed);
        let mut data = SUBJECT_LABEL.to_vec();
        data.extend_from_slice(who.as_bytes());
        assert_eq!(plain, digest::digest(&digest::SHA256, &data).as_ref());
        assert_eq!(unhex("0aff"), Some(vec![10, 255]));
        assert_eq!(unhex("0"), None);
    }
}
