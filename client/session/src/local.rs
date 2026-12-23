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
//!   app's is [`LocalDbs`], SQLCipher with its key in the OS keychain).
//!   Any failure is logged and the outbox stays in memory. A database
//!   that can never be read (its key gone from the keychain) is never
//!   wiped by itself (G84): it may hold sends that haven't gone out. The
//!   session says so ([`Session::local_lost`], [`SessionEvent::LocalLost`])
//!   and the person chooses to start fresh ([`Session::start_local_over`])
//!   or keep it: it is asked about again at the next launch.
//! - **Wiped:** the engine wipes the one it holds on signing out or in and
//!   when the server ends the session; the session wipes the person's too
//!   when the engine says to forget them, in case it couldn't be opened
//!   (F-O4).
//! - **Written off the UI thread** (G85): the database is handed to the
//!   engine behind a writer thread of its own
//!   ([`kizuna_client_host_native::local_db::Writer`]).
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
use kizuna_client_host_native::local_db::{LocalDb, LocalDbs, Writer};

use crate::{Session, SessionEvent, log_warn, wall_clock_ms};

/// Why a person's store didn't open; the text is for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// It can never be read as it is (its key gone from the keychain, or
    /// a key that doesn't open it). Kept, untouched, until the person
    /// starts over ([`LocalStores::start_over`]).
    Lost(String),
    /// Not now: the keychain locked, a newer build's, the disk.
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Lost(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

/// Where each person's local database is, per server.
pub trait LocalStores {
    /// `person`'s store at `server`, made the first time.
    ///
    /// # Errors
    /// It can't be opened now, or can never be read as it is
    /// ([`OpenError::Lost`]: it is kept as it is).
    fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, OpenError>;

    /// `person`'s store at `server` made again, empty: what is there is
    /// wiped first (the person chose to start fresh).
    ///
    /// # Errors
    /// It couldn't be wiped or made; the text is for the log.
    fn start_over(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String>;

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
    fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, OpenError> {
        match self.open_kept(server, person) {
            Ok(db) => Ok(on_its_own_thread(db)),
            Err(e) if e.is_lost() => Err(OpenError::Lost(e.to_string())),
            Err(e) => Err(OpenError::Failed(e.to_string())),
        }
    }

    fn start_over(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String> {
        LocalDbs::start_over(self, server, person)
            .map(on_its_own_thread)
            .map_err(|e| e.to_string())
    }

    fn wipe(&self, server: &str, person: &str) -> Result<(), String> {
        LocalDbs::wipe(self, server, person).map_err(|e| e.to_string())
    }

    fn wipe_server(&self, server: &str) -> Result<(), String> {
        LocalDbs::wipe_server(self, server).map_err(|e| e.to_string())
    }
}

/// `db`, written on a thread of its own (G85: never the UI's); here if
/// that thread can't start.
fn on_its_own_thread(db: LocalDb) -> Box<dyn LocalStore> {
    match Writer::new(Box::new(db)) {
        Ok(writer) => Box::new(writer),
        Err(db) => {
            log_warn("the local database's writer didn't start; it writes on the UI thread");
            db
        }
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
            Err(e) => {
                log_warn(&format!(
                    "{e}; your messages on their way are kept in memory only"
                ));
                if matches!(e, OpenError::Lost(_)) {
                    self.set_local_lost(true, cx);
                }
            }
        }
    }

    /// The person's local database can never be read as it is (its key
    /// is gone from the keychain): kept, untouched, until they choose to
    /// start fresh ([`Session::start_local_over`]); meanwhile what they
    /// send waits in memory only. Asked again at the next launch.
    #[must_use]
    pub const fn local_lost(&self) -> bool {
        self.local_lost
    }

    /// The person chose to start fresh: their database that can't be read
    /// is wiped and made again, empty, and what waits in memory is kept
    /// in it from now on. Logged if that fails (it stays lost).
    pub fn start_local_over(&mut self, cx: &mut Context<Self>) {
        let (Some(stores), Some(base), Some(person)) = (
            self.host.local.clone(),
            self.host.base_url.clone(),
            self.local_person.clone(),
        ) else {
            return;
        };
        if !self.local_lost {
            return;
        }
        match stores.start_over(&base, &person) {
            Ok(store) => {
                let now = self.now(cx);
                self.engine.open_local(store, wall_clock_ms(), now);
                self.set_local_lost(false, cx);
                self.pump(cx);
            }
            Err(e) => log_warn(&format!("starting the local database over: {e}")),
        }
    }

    fn set_local_lost(&mut self, lost: bool, cx: &mut Context<Self>) {
        if self.local_lost != lost {
            self.local_lost = lost;
            cx.emit(SessionEvent::LocalLost);
        }
    }

    /// Deletes the store of the person last opened for (their session
    /// ended), whether or not it opened: the engine wiped the one it held;
    /// the files kept for their previews; and those made for them to send.
    pub(crate) fn wipe_local(&mut self, cx: &mut Context<Self>) {
        self.forget_previews();
        self.forget_made_files();
        self.set_local_lost(false, cx);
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

    /// Waits until everything given to the person's local database is written: what a view
    /// kept as the app quits, after the session's own.
    pub fn write_local_now(&mut self) {
        self.engine.flush_local();
    }

    /// As the app quits: what the engine keeps is written, unless the
    /// person's session couldn't be kept in the vault (the next launch
    /// starts signed out, so nothing of theirs may stay): then their
    /// database goes.
    pub(crate) fn at_quit(&mut self, cx: &mut Context<Self>) {
        if self.unkept {
            self.engine.wipe_local();
            self.wipe_local(cx);
        } else {
            self.engine.keep_snapshots_now();
            self.made_files_at_quit();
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

    use super::{LocalStores, OpenError};

    type Shared = Arc<Mutex<MemoryStore>>;

    /// What a test's "disk" holds, and what was asked of it.
    #[derive(Default)]
    struct Disk {
        stores: BTreeMap<(String, String), Shared>,
        /// Each open, in order: (server, person).
        opened: Vec<(String, String)>,
        /// Refuse to open (a locked keychain).
        locked: bool,
        /// Stores that can never be read (their key gone), until started over.
        lost: Vec<(String, String)>,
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

        /// `person`'s store at `server` is there and can never be read
        /// (its key gone), until started over.
        pub fn lose_key(&self, server: &str, person: &str) {
            self.make(server, person);
            self.lock()
                .lost
                .push((server.to_owned(), person.to_owned()));
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, Disk> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    impl LocalStores for MemoryStores {
        fn open(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, OpenError> {
            let mut disk = self.lock();
            if disk.locked {
                return Err(OpenError::Failed("the local database's key: locked".into()));
            }
            let at = (server.to_owned(), person.to_owned());
            disk.opened.push(at.clone());
            if disk.lost.contains(&at) {
                return Err(OpenError::Lost("the local database's key is gone".into()));
            }
            let shared = disk.stores.entry(at.clone()).or_default().clone();
            Ok(Box::new(Handle {
                shared,
                disk: self.clone(),
                at,
            }))
        }

        fn start_over(&self, server: &str, person: &str) -> Result<Box<dyn LocalStore>, String> {
            LocalStores::wipe(self, server, person)?;
            self.open(server, person).map_err(|e| e.to_string())
        }

        fn wipe(&self, server: &str, person: &str) -> Result<(), String> {
            let at = (server.to_owned(), person.to_owned());
            let mut disk = self.lock();
            disk.stores.remove(&at);
            disk.lost.retain(|lost| *lost != at);
            Ok(())
        }

        fn wipe_server(&self, server: &str) -> Result<(), String> {
            // One whose key is gone stays (G84), as the app's does.
            let mut disk = self.lock();
            let lost = disk.lost.clone();
            disk.stores
                .retain(|key, _| key.0 != server || lost.contains(key));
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
