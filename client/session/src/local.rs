//! What this device keeps for the signed-in person (O4, O5): their local
//! database, opened for them on this server and handed to the engine
//! ([`kizuna_client_engine::Engine::open_local`]), which shows the
//! snapshots it holds at once and keeps the outbox and the snapshots in
//! it.
//!
//! - **When:** as the session starts with someone signed in (before the
//!   first poll: the window opens on the last state, whatever the
//!   network), and after each browser sign-in.
//! - **Whose:** one database per person per server ([`LocalStores`]; the
//!   app's is [`LocalDbs`], SQLCipher with its key in the OS keychain). A
//!   database that can never be read starts over, empty
//!   ([`LocalDbs::open_or_start_over`]); any other failure (the keychain
//!   locked, a newer build's) is logged, and the outbox stays in memory.
//! - **Wiped:** the engine wipes the one it holds on signing out or in and
//!   when the server ends the session; the session wipes the person's too
//!   when the engine says to forget them, in case it couldn't be opened
//!   (F-O4).
//! - **Kept as the app quits:** every snapshot is written then
//!   ([`kizuna_client_engine::Engine::keep_snapshots_now`]), unless the
//!   session couldn't be kept in the vault: the next launch is signed out,
//!   so the database goes instead. A launch with nobody signed in (the
//!   vault said so; not one that couldn't be read) wipes that server's
//!   databases ([`LocalStores::wipe_server`]); other servers' stay.

use std::sync::Arc;

use gpui::Context;
use kizuna_client_core::backend::{Answered, CommandId};
use kizuna_client_engine::local_store::LocalStore;
use kizuna_client_host_native::local_db::LocalDbs;

use crate::{Session, log_warn, wall_clock_ms};

/// Where each person's local database is, per server.
pub trait LocalStores {
    /// `person`'s store at `server`, made the first time.
    ///
    /// # Errors
    /// It can't be opened now; the text is for the log.
    fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String>;

    /// Deletes `person`'s store at `server` (nothing there is fine).
    ///
    /// # Errors
    /// Part of it couldn't be deleted; the text is for the log.
    fn wipe(&self, server: &str, person: &str) -> Result<(), String>;

    /// Deletes every person's store at `server` (the app starts there
    /// with nobody signed in: nothing of anyone's may stay; other
    /// servers' stores stay).
    ///
    /// # Errors
    /// Part of it couldn't be deleted; the text is for the log.
    fn wipe_server(&self, server: &str) -> Result<(), String>;
}

impl LocalStores for LocalDbs {
    fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String> {
        let (db, started_over) = self
            .open_or_start_over(server, person)
            .map_err(|e| e.to_string())?;
        if let Some(why) = started_over {
            log_warn(&format!("{why}; started over with an empty one"));
        }
        Ok(Box::new(db))
    }

    fn wipe(&self, server: &str, person: &str) -> Result<(), String> {
        LocalDbs::wipe(self, server, person).map_err(|e| e.to_string())
    }

    fn wipe_server(&self, server: &str) -> Result<(), String> {
        LocalDbs::wipe_server(self, server).map_err(|e| e.to_string())
    }
}

/// The app's: `local/` in its state folder, keys in the OS keychain.
#[must_use]
pub fn app_stores() -> Option<Arc<dyn LocalStores>> {
    LocalDbs::app().map(|dbs| Arc::new(dbs) as Arc<dyn LocalStores>)
}

impl Session {
    /// Opens the signed-in person's store and hands it to the engine (live,
    /// with stores supplied). A store that won't open is logged; the
    /// outbox stays in memory.
    pub(crate) fn open_local(&mut self, cx: &mut Context<Self>) {
        let (Some(stores), Some(base)) = (self.host.local.clone(), self.host.base_url.clone())
        else {
            return;
        };
        let Some(person) = self
            .engine
            .account()
            .filter(|_| self.engine.is_live())
            .map(|a| a.principal.id.clone())
        else {
            return;
        };
        self.local_person = Some(person.clone());
        match stores.open(&base, &person) {
            Ok(store) => {
                let now = self.now(cx);
                self.engine.open_local(store, wall_clock_ms(), now);
            }
            Err(e) => log_warn(&format!(
                "{e}; your messages on their way are kept in memory only"
            )),
        }
    }

    /// Deletes the store of the person last opened for (their session
    /// ended), whether or not it opened: the engine wiped the one it held.
    pub(crate) fn wipe_local(&mut self) {
        let Some(person) = self.local_person.take() else {
            return;
        };
        let (Some(stores), Some(base)) = (&self.host.local, &self.host.base_url) else {
            return;
        };
        if let Err(e) = stores.wipe(base, &person) {
            log_warn(&format!("wiping the local database: {e}"));
        }
    }

    /// Writes everything the engine keeps of the person now.
    pub fn keep_snapshots_now(&mut self) {
        self.engine.keep_snapshots_now();
    }

    /// As the app quits: what the engine keeps is written, unless the
    /// person's session couldn't be kept in the vault (the next launch
    /// starts signed out, so nothing of theirs may stay): then their
    /// database goes.
    pub(crate) fn at_quit(&mut self) {
        if self.unkept {
            self.engine.wipe_local();
            self.wipe_local();
        } else {
            self.engine.keep_snapshots_now();
        }
    }

    /// Whether quitting leaves nothing of the person on this device (their
    /// session couldn't be kept in the vault: the session's own quit, which
    /// runs first, wipes their database), so nothing more of theirs may go
    /// out or be kept.
    #[must_use]
    pub fn leaves_nothing_at_quit(&self) -> bool {
        self.unkept
    }

    /// Ends once each of commands `ids` is answered, for the app's last
    /// moments as it quits (no poll comes then; GPUI bounds the wait).
    /// `None` for a backend that only changes when polled.
    #[must_use]
    pub fn answers_to(&self, ids: &[CommandId]) -> Option<Answered> {
        self.engine.answers_to(ids)
    }

    /// The window has the last state to show before the server answers
    /// (the rail came back from this device's store).
    #[must_use]
    pub fn opened_from_cache(&self) -> bool {
        self.engine.opened_from_cache()
    }
}

/// Stores in memory, shared like files on a disk (tests): each person's
/// at each server, kept across sessions.
#[cfg(any(test, feature = "test-support"))]
pub mod memory {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use kizuna_client_engine::local_store::{
        Batch, Entry, LocalStore, MemoryStore, StoreError, Table,
    };

    use super::LocalStores;

    type Shared = Arc<Mutex<MemoryStore>>;

    /// What a test's "disk" holds, and what was asked of it.
    #[derive(Default)]
    struct Disk {
        stores: BTreeMap<(String, String), Shared>,
        /// Each open, in order: (server, person).
        opened: Vec<(String, String)>,
        /// Refuse to open (a locked keychain).
        locked: bool,
    }

    /// [`LocalStores`] in memory.
    #[derive(Clone, Default)]
    pub struct MemoryStores(Arc<Mutex<Disk>>);

    impl MemoryStores {
        /// Each open so far, in order: (server, person).
        #[must_use]
        pub fn opened(&self) -> Vec<(String, String)> {
            self.lock().opened.clone()
        }

        /// Whether `person`'s store at `server` is there.
        #[must_use]
        pub fn has(&self, server: &str, person: &str) -> bool {
            self.lock()
                .stores
                .contains_key(&(server.to_owned(), person.to_owned()))
        }

        /// `person`'s store at `server` is there, empty (an earlier run's).
        pub fn make(&self, server: &str, person: &str) {
            self.lock()
                .stores
                .entry((server.to_owned(), person.to_owned()))
                .or_default();
        }

        /// Opening fails from now on (or works again).
        pub fn lock_keychain(&self, locked: bool) {
            self.lock().locked = locked;
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, Disk> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    impl LocalStores for MemoryStores {
        fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String> {
            let mut disk = self.lock();
            if disk.locked {
                return Err("the local database's key: locked".into());
            }
            let at = (server.to_owned(), person.to_owned());
            disk.opened.push(at.clone());
            let shared = disk.stores.entry(at.clone()).or_default().clone();
            Ok(Box::new(Handle {
                shared,
                disk: self.clone(),
                at,
            }))
        }

        fn wipe(&self, server: &str, person: &str) -> Result<(), String> {
            self.lock()
                .stores
                .remove(&(server.to_owned(), person.to_owned()));
            Ok(())
        }

        fn wipe_server(&self, server: &str) -> Result<(), String> {
            self.lock().stores.retain(|(at, _), _| at != server);
            Ok(())
        }
    }

    /// One open store.
    struct Handle {
        shared: Shared,
        disk: MemoryStores,
        at: (String, String),
    }

    impl Handle {
        fn store(&self) -> std::sync::MutexGuard<'_, MemoryStore> {
            self.shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    impl LocalStore for Handle {
        fn format(&self) -> Result<u32, StoreError> {
            self.store().format()
        }

        fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
            self.store().get(table, key)
        }

        fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
            self.store().scan(table, prefix)
        }

        fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
            self.store().apply(batch)
        }

        fn wipe(self: Box<Self>) -> Result<(), StoreError> {
            self.disk.lock().stores.remove(&self.at);
            Ok(())
        }
    }
}
