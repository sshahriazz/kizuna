//! [`LocalDb`]: one open database, as the engine's `LocalStore`.

use std::path::PathBuf;
use std::sync::Arc;

use kizuna_client_engine::local_store::{Batch, Entry, LocalStore, StoreError, Table, Write};
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};

use super::KeyStore;

/// An account's database, open and keyed ([`super::LocalDbs::open`]).
/// Closed when dropped; [`LocalStore::wipe`] deletes it and its key.
pub struct LocalDb {
    pub(super) conn: Connection,
    root: PathBuf,
    name: String,
    keys: Arc<dyn KeyStore>,
}

impl LocalDb {
    pub(super) fn new(
        conn: Connection,
        root: PathBuf,
        name: String,
        keys: Arc<dyn KeyStore>,
    ) -> Self {
        Self {
            conn,
            root,
            name,
            keys,
        }
    }
}

/// Which database it is, never where or what it holds.
impl std::fmt::Debug for LocalDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalDb").field("name", &self.name).finish()
    }
}

/// The SQL table that keeps `table` (made by the migrations).
fn table_name(table: Table) -> &'static str {
    match table {
        Table::Snapshots => "snapshots",
        Table::Outbox => "outbox",
        Table::Drafts => "drafts",
    }
}

/// SQLite's failure as the port's: what can't be read back is damaged,
/// the rest may work later. SQLite's words name no value or path.
fn store_error(e: rusqlite::Error) -> StoreError {
    match &e {
        rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::FromSqlConversionFailure(..)
        | rusqlite::Error::IntegralValueOutOfRange(..) => StoreError::Damaged(e.to_string()),
        _ => match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
                StoreError::Damaged(e.to_string())
            }
            _ => StoreError::Unavailable(e.to_string()),
        },
    }
}

/// The smallest key after every key that starts with `prefix`: the prefix
/// up to its last byte below 0xFF, that byte one higher. `None` when no
/// key is (an empty prefix, or only 0xFF bytes).
fn prefix_end(prefix: &[u8]) -> Option<Vec<u8>> {
    let last = prefix.iter().rposition(|&byte| byte != 0xFF)?;
    let mut end = prefix.get(..=last)?.to_vec();
    *end.last_mut()? += 1;
    Some(end)
}

impl LocalStore for LocalDb {
    fn format(&self) -> Result<u32, StoreError> {
        let format: Option<u32> = self
            .conn
            .query_row("SELECT value FROM meta WHERE name = 'format'", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(store_error)?;
        Ok(format.unwrap_or(0))
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        let sql = format!("SELECT value FROM {} WHERE key = ?1", table_name(table));
        self.conn
            .query_row(&sql, [key], |row| row.get(0))
            .optional()
            .map_err(store_error)
    }

    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
        let name = table_name(table);
        let end = prefix_end(prefix);
        // BLOBs compare as bytes, as the port's keys sort.
        let sql = if end.is_some() {
            format!("SELECT key, value FROM {name} WHERE key >= ?1 AND key < ?2 ORDER BY key")
        } else {
            format!("SELECT key, value FROM {name} WHERE key >= ?1 ORDER BY key")
        };
        let mut statement = self.conn.prepare(&sql).map_err(store_error)?;
        let entry = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Entry> {
            Ok(Entry {
                key: row.get(0)?,
                value: row.get(1)?,
            })
        };
        let rows = match &end {
            Some(end) => statement.query_map(params![prefix, end], entry),
            None => statement.query_map([prefix], entry),
        };
        let rows = rows.map_err(store_error)?;
        rows.collect::<Result<_, _>>().map_err(store_error)
    }

    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
        if batch.is_empty() {
            return Ok(());
        }
        // Rolled back when dropped: all or none.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(store_error)?;
        for write in batch.writes() {
            let done = match write {
                Write::Put { table, key, value } => tx.execute(
                    &format!(
                        "INSERT INTO {} (key, value) VALUES (?1, ?2) \
                         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                        table_name(*table)
                    ),
                    params![key, value],
                ),
                Write::Delete { table, key } => tx.execute(
                    &format!("DELETE FROM {} WHERE key = ?1", table_name(*table)),
                    [key],
                ),
                Write::Clear(table) => {
                    tx.execute(&format!("DELETE FROM {}", table_name(*table)), [])
                }
                Write::SetFormat(version) => tx.execute(
                    "INSERT INTO meta (name, value) VALUES ('format', ?1) \
                     ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                    [version],
                ),
            };
            done.map_err(store_error)?;
        }
        tx.commit().map_err(store_error)
    }

    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        let Self {
            conn,
            root,
            name,
            keys,
        } = *self;
        // Closed first: Windows can't delete an open file, and an open
        // connection would write its journal again.
        drop(conn.close());
        super::wipe(&*keys, &root, &name).map_err(|e| StoreError::Unavailable(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::prefix_end;

    #[test]
    fn a_prefix_ends_before_the_next_group() {
        assert_eq!(prefix_end(b""), None);
        assert_eq!(prefix_end(&[0xFF, 0xFF]), None);
        assert_eq!(prefix_end(&[1]), Some(vec![2]));
        assert_eq!(prefix_end(&[1, 0xFF]), Some(vec![2]));
        assert_eq!(prefix_end(&[1, 0xFE, 0xFF]), Some(vec![1, 0xFF]));
        assert_eq!(prefix_end(b"msg/"), Some(b"msg0".to_vec()));
    }
}
