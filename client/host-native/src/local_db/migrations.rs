//! The database's schema, as numbered steps. Step `n` takes a database
//! from version `n - 1` to `n`; SQLite's `user_version` says how many have
//! run. Each step runs in its own transaction with its version, so a step
//! that fails leaves the database as the one before left it.
//!
//! **Adding one:** append a step, never edit one that shipped. The tables
//! are the port's (`kizuna_client_engine::local_store::Table`): a new table
//! there is a new step here.

use rusqlite::{Connection, TransactionBehavior};

use super::DbError;
use super::open::sql;

/// Every step, oldest first.
pub(super) const MIGRATIONS: &[&str] = &[V1, V2];

/// 1 (O3): the engine's layout version (`meta`'s `format`), the stores'
/// snapshots and the outbox. STRICT: a key or value that isn't bytes is
/// refused, never converted.
const V1: &str = "
CREATE TABLE meta (name TEXT PRIMARY KEY NOT NULL, value INTEGER NOT NULL) STRICT;
CREATE TABLE snapshots (key BLOB PRIMARY KEY NOT NULL, value BLOB NOT NULL) STRICT;
CREATE TABLE outbox (key BLOB PRIMARY KEY NOT NULL, value BLOB NOT NULL) STRICT;
";

/// 2 (G97): the drafts the server doesn't have yet.
const V2: &str = "
CREATE TABLE drafts (key BLOB PRIMARY KEY NOT NULL, value BLOB NOT NULL) STRICT;
";

/// Runs the steps `conn` hasn't had yet.
///
/// # Errors
/// [`DbError::Newer`] when the database has had more steps than this build
/// knows (left untouched); a step that failed (rolled back).
pub(super) fn migrate(conn: &mut Connection, steps: &[&str]) -> Result<(), DbError> {
    let known = u32::try_from(steps.len()).unwrap_or(u32::MAX);
    let found: u32 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(sql)?;
    if found > known {
        return Err(DbError::Newer { found, known });
    }
    let done = usize::try_from(found).unwrap_or(usize::MAX);
    for (version, step) in (1_u32..).zip(steps).skip(done) {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        tx.execute_batch(step).map_err(sql)?;
        tx.pragma_update(None, "user_version", version)
            .map_err(sql)?;
        tx.commit().map_err(sql)?;
    }
    Ok(())
}
