//! What the app keeps on this device between runs (plan step C5.3): the
//! [`LocalStore`] port. The engine says what to keep; the host keeps it.
//!
//! - **What it is:** a few [`Table`]s, each an ordered map from key bytes
//!   to value bytes, plus the version of the engine's own layout of them
//!   ([`LocalStore::format`]). Keys sort as bytes do (a shorter key before
//!   a longer one it starts), so a big-endian number keeps its order and a
//!   prefix finds a group ([`LocalStore::scan`]).
//! - **Who uses it:** the outbox kept across quitting (O4, [`Table::Outbox`])
//!   and the stores' snapshots the app opens with before the server
//!   answers, with how far each channel is synced (O5,
//!   [`Table::Snapshots`]), and the drafts the server doesn't have yet
//!   (G97, [`Table::Drafts`]). What goes in the values (and its format) is
//!   theirs; the store never looks inside.
//! - **Writes go together:** a [`Batch`] is applied whole or not at all
//!   ([`LocalStore::apply`]), so a snapshot and its sync position, or an
//!   outbox entry and the format, never disagree after a crash.
//! - **Wiped** on signing out or a revoked session ([`LocalStore::wipe`]):
//!   the host deletes the data and its key.
//! - **Two versions, two owners.** The host's storage has its own schema
//!   and migrates it (SQL tables, `kizuna-client-host-native`'s
//!   `local_db`); [`LocalStore::format`] is the engine's layout of the
//!   values, which only the engine reads, checks and changes (O4, O5).
//!
//! **Sans-IO** (ADR 038): this crate only names the port. The desktop's
//! store is SQLite with SQLCipher, its key in the OS keychain
//! (`kizuna-client-host-native`'s `local_db`); [`MemoryStore`] keeps it in
//! memory, for tests and the simulation (Sample mode). Every store passes
//! [`conformance::check`].

pub mod conformance;
mod memory;

pub use memory::MemoryStore;

/// One of the store's tables: an ordered map from key bytes to value
/// bytes. Adding one is a new table in each host's schema (a migration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Table {
    /// The stores' snapshots and how far each channel is synced (O5): what
    /// the app shows at launch, before (or without) the server.
    Snapshots,
    /// Commands not yet answered by the server, kept across quitting (O4),
    /// in the order of their keys.
    Outbox,
    /// Drafts the server doesn't have yet, one per conversation (G97).
    Drafts,
}

impl Table {
    /// Every table.
    pub const ALL: [Self; 3] = [Self::Snapshots, Self::Outbox, Self::Drafts];
}

/// What can go wrong reading or writing. The text is for the log: it names
/// what failed, never a value, a key or a file's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// Can't be read or written now (the disk is full, the file is locked
    /// by another copy of the app, a read failed): what is kept is intact,
    /// and a later try may work.
    Unavailable(String),
    /// What is kept can't be read back (damaged): start over with a wiped
    /// store.
    Damaged(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(what) => write!(f, "the local store is unavailable: {what}"),
            Self::Damaged(what) => write!(f, "the local store is damaged: {what}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// A kept entry, as [`LocalStore::scan`] returns it. Its `Debug` shows the
/// key and only the value's length (values hold messages).
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("key", &self.key)
            .field("value", &format_args!("<{} bytes>", self.value.len()))
            .finish()
    }
}

/// One change in a [`Batch`].
#[derive(Clone, PartialEq, Eq)]
pub enum Write {
    /// Keep `value` under `key` (replacing what was there).
    Put {
        table: Table,
        key: Vec<u8>,
        value: Vec<u8>,
    },
    /// Forget `key` (nothing kept is fine).
    Delete { table: Table, key: Vec<u8> },
    /// Forget everything in the table.
    Clear(Table),
    /// The engine's layout of what is kept is now this version
    /// ([`LocalStore::format`]).
    SetFormat(u32),
}

impl std::fmt::Debug for Write {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Put { table, key, value } => f
                .debug_struct("Put")
                .field("table", table)
                .field("key", key)
                .field("value", &format_args!("<{} bytes>", value.len()))
                .finish(),
            Self::Delete { table, key } => f
                .debug_struct("Delete")
                .field("table", table)
                .field("key", key)
                .finish(),
            Self::Clear(table) => f.debug_tuple("Clear").field(table).finish(),
            Self::SetFormat(version) => f.debug_tuple("SetFormat").field(version).finish(),
        }
    }
}

/// Changes applied together, in order, all or none
/// ([`LocalStore::apply`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    writes: Vec<Write>,
}

impl Batch {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps `value` under `key` in `table`.
    pub fn put(
        &mut self,
        table: Table,
        key: impl Into<Vec<u8>>,
        value: impl Into<Vec<u8>>,
    ) -> &mut Self {
        self.writes.push(Write::Put {
            table,
            key: key.into(),
            value: value.into(),
        });
        self
    }

    /// Forgets `key` in `table`.
    pub fn delete(&mut self, table: Table, key: impl Into<Vec<u8>>) -> &mut Self {
        self.writes.push(Write::Delete {
            table,
            key: key.into(),
        });
        self
    }

    /// Forgets everything in `table`.
    pub fn clear(&mut self, table: Table) -> &mut Self {
        self.writes.push(Write::Clear(table));
        self
    }

    /// Sets the engine's layout version ([`LocalStore::format`]).
    pub fn set_format(&mut self, version: u32) -> &mut Self {
        self.writes.push(Write::SetFormat(version));
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty()
    }

    /// The changes, in the order they apply.
    #[must_use]
    pub fn writes(&self) -> &[Write] {
        &self.writes
    }
}

/// A batch to build, where [`LocalStore::apply_made`] builds it.
pub type MakeBatch = Box<dyn FnOnce() -> Made + Send>;

/// What [`MakeBatch`] built: the batch, and what it couldn't keep (each a
/// line for the log).
#[derive(Debug, Default)]
pub struct Made {
    pub batch: Batch,
    pub warnings: Vec<String>,
}

/// Where the app keeps what it needs between runs (the port; the host
/// implements it). Calls are synchronous and short: one small transaction
/// each. Implementations fail closed: data they can't read is an error,
/// never empty or unencrypted.
pub trait LocalStore: Send {
    /// The version of the engine's layout of what is kept: `0` for a store
    /// nothing has set it in (a new one), else the last
    /// [`Batch::set_format`] applied.
    ///
    /// # Errors
    /// The store can't be read.
    fn format(&self) -> Result<u32, StoreError>;

    /// What is kept under `key` in `table`, if anything.
    ///
    /// # Errors
    /// The store can't be read.
    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError>;

    /// Every entry of `table` whose key starts with `prefix` (all of them
    /// for an empty prefix), in key order.
    ///
    /// # Errors
    /// The store can't be read.
    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError>;

    /// Applies `batch`'s writes in order, all or none.
    ///
    /// # Errors
    /// The store can't be written; nothing in `batch` was applied.
    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError>;

    /// Deletes everything kept, for good (signed out, or the session was
    /// revoked), with whatever protects it (the desktop's key). The store
    /// is gone after this, whatever the result.
    ///
    /// # Errors
    /// Part of it couldn't be deleted; the host's own wipe can try again.
    fn wipe(self: Box<Self>) -> Result<(), StoreError>;

    /// Applies the batch `make` builds, all or none, like
    /// [`LocalStore::apply`]: here, now, by default; a store may build and
    /// write it later, off the caller's thread (the desktop's: on a thread
    /// of its own, G85), in the order it was given among the other calls.
    /// Returns what `make` couldn't keep (for the log) when it ran here; a
    /// store that runs it later logs that itself.
    ///
    /// # Errors
    /// The store can't be written. A store that writes later says so at
    /// a later call (any of them), or at [`LocalStore::flush`].
    fn apply_made(&mut self, make: MakeBatch) -> Result<Vec<String>, StoreError> {
        let made = make();
        self.apply(&made.batch)?;
        Ok(made.warnings)
    }

    /// Returns once every write given so far is written (the app quits;
    /// the computer sleeps). Nothing to wait for by default.
    ///
    /// # Errors
    /// A write given earlier failed.
    fn flush(&mut self) -> Result<(), StoreError> {
        Ok(())
    }

    /// Keeps `value` under `key` in `table`: a batch of one.
    ///
    /// # Errors
    /// The store can't be written.
    fn put(&mut self, table: Table, key: &[u8], value: &[u8]) -> Result<(), StoreError> {
        let mut batch = Batch::new();
        batch.put(table, key, value);
        self.apply(&batch)
    }

    /// Forgets `key` in `table`: a batch of one.
    ///
    /// # Errors
    /// The store can't be written.
    fn delete(&mut self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        let mut batch = Batch::new();
        batch.delete(table, key);
        self.apply(&batch)
    }
}

#[cfg(test)]
mod tests;
