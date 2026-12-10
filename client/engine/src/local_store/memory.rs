//! [`MemoryStore`]: the local store in memory, for tests and the
//! simulation (Sample mode keeps nothing between runs).

use std::collections::BTreeMap;
use std::ops::Bound;

use super::{Batch, Entry, LocalStore, StoreError, Table, Write};

/// Kept in memory only: gone when dropped. Cloning it copies what it holds
/// (a test's "the app started again").
#[derive(Clone, Default)]
pub struct MemoryStore {
    tables: BTreeMap<Table, BTreeMap<Vec<u8>, Vec<u8>>>,
    format: u32,
}

impl MemoryStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// How much it holds, never what (values hold messages).
impl std::fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let entries: usize = self.tables.values().map(BTreeMap::len).sum();
        f.debug_struct("MemoryStore")
            .field("format", &self.format)
            .field("entries", &entries)
            .finish()
    }
}

impl LocalStore for MemoryStore {
    fn format(&self) -> Result<u32, StoreError> {
        Ok(self.format)
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self
            .tables
            .get(&table)
            .and_then(|entries| entries.get(key))
            .cloned())
    }

    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
        let Some(entries) = self.tables.get(&table) else {
            return Ok(Vec::new());
        };
        Ok(entries
            .range::<[u8], _>((Bound::Included(prefix), Bound::Unbounded))
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| Entry {
                key: key.clone(),
                value: value.clone(),
            })
            .collect())
    }

    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
        // Nothing here can fail part way, so in order is all or none.
        for write in batch.writes() {
            match write {
                Write::Put { table, key, value } => {
                    self.tables
                        .entry(*table)
                        .or_default()
                        .insert(key.clone(), value.clone());
                }
                Write::Delete { table, key } => {
                    if let Some(entries) = self.tables.get_mut(table) {
                        entries.remove(key);
                    }
                }
                Write::Clear(table) => {
                    self.tables.remove(table);
                }
                Write::SetFormat(version) => self.format = *version,
            }
        }
        Ok(())
    }

    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        Ok(())
    }
}
