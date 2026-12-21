//! The desktop's local database (plan step C5.3, docs/02 §15.3): the
//! engine's `LocalStore` port as SQLite with SQLCipher compiled in, one
//! encrypted file per account, its key in the OS keychain.
//!
//! - **Where:** `local/<name>/store.db` in the app's state folder (beside
//!   [`crate::prefs`]' files), where `<name>` stands for the server and the
//!   person ([`LocalDbs::open`]); the folders are the owner's alone (0700,
//!   the file 0600; Windows: the user's own AppData).
//! - **The key:** 32 random bytes made when the database is, kept in the
//!   keychain first (`keys`), handed to SQLCipher as a raw key (no
//!   passphrase stretching: it is random already). Never written to disk
//!   or a log.
//! - **Fails closed:** a database whose key is gone ([`DbError::KeyLost`])
//!   or doesn't open it ([`DbError::Unreadable`]) stays shut, untouched,
//!   until it is wiped; a build without SQLCipher refuses to open anything
//!   ([`DbError::NoEncryption`]). Nothing is ever kept unencrypted. The
//!   app opens with [`LocalDbs::open_kept`]: a key the keychain didn't
//!   give is asked for again before the database counts as lost, and one
//!   that can never be read is never wiped by itself (G84): it may hold
//!   sends that haven't gone out. The person chooses to start fresh
//!   ([`LocalDbs::start_over`]) or keeps it for the next launch.
//! - **Migrations:** numbered steps, each in its own transaction with
//!   `user_version` (`migrations`); a database from a newer build is left
//!   alone ([`DbError::Newer`]).
//! - **Wiping** (signing out or in, a revoked session: the engine wipes
//!   the one it holds, the app's session any it couldn't open): the key
//!   first, so
//!   whatever deleting the files leaves can never be read, then the
//!   account's folder ([`LocalDbs::wipe`], every one of a server's
//!   ([`LocalDbs::wipe_server`]: the app starts there with nobody signed
//!   in), [`LocalDbs::wipe_all`], or the open database's
//!   `LocalStore::wipe`).
//!
//! SQLCipher's crypto per OS (Cargo.toml): Apple's CommonCrypto on macOS;
//! OpenSSL 3, built from source and linked in, on Windows and Linux. One
//! binary either way.

mod keys;
mod migrations;
mod open;
mod sql;
mod writer;

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use keys::{DbKey, KEY_BYTES, KeyError, KeyStore, KeychainKeys, MemoryKeys};
pub use sql::LocalDb;
pub use writer::Writer;

use crate::prefs::Prefs;

/// The databases' folder in the app's state folder.
const FOLDER: &str = "local";

/// Why a database couldn't be opened or wiped. The text names what
/// failed, never a key or a file's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbError {
    /// The keychain can't be used now (locked, refused, none). Opening:
    /// nothing was opened or made. Wiping: the files went anyway; the key,
    /// which opens nothing now, is left.
    Keychain(String),
    /// The database is there but its key is gone from the keychain (or
    /// isn't a key): it can never be read. Wipe it to start over.
    KeyLost,
    /// The database doesn't open with its key: a wrong key, or a damaged
    /// file. Left untouched; wipe it to start over.
    Unreadable,
    /// This build's SQLite can't encrypt (no SQLCipher): refused rather
    /// than kept unencrypted.
    NoEncryption,
    /// Made by a newer build: its schema version, and the newest this
    /// build knows. Left untouched.
    Newer { found: u32, known: u32 },
    /// The disk: a folder or file couldn't be made, read or deleted.
    Io(String),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Keychain(why) => write!(f, "the local database's key: {why}"),
            Self::KeyLost => f.write_str("the local database's key is gone"),
            Self::Unreadable => f.write_str("the local database doesn't open with its key"),
            Self::NoEncryption => f.write_str("this build can't encrypt the local database"),
            Self::Newer { found, known } => write!(
                f,
                "the local database is from a newer build (schema {found}, this build knows {known})"
            ),
            Self::Io(why) => write!(f, "the local database: {why}"),
        }
    }
}

impl std::error::Error for DbError {}

impl DbError {
    /// It can never be read as it is (its key gone, or a key that doesn't
    /// open it): only starting over opens anything there.
    #[must_use]
    pub const fn is_lost(&self) -> bool {
        matches!(self, Self::KeyLost | Self::Unreadable)
    }
}

/// How many more times [`LocalDbs::open_kept`] asks the keychain for a
/// key it didn't give.
pub const KEY_ASKS: u32 = 2;

/// How long [`LocalDbs::open_kept`] waits before asking again.
pub const KEY_ASK_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

impl From<KeyError> for DbError {
    fn from(e: KeyError) -> Self {
        match e {
            KeyError::Unavailable(why) => Self::Keychain(why),
            KeyError::Damaged => Self::KeyLost,
        }
    }
}

fn io(e: std::io::Error) -> DbError {
    // The kind only: the OS's text can carry the path.
    DbError::Io(e.kind().to_string())
}

/// Every account's database on this computer: a folder of them, and where
/// their keys are kept.
pub struct LocalDbs {
    root: PathBuf,
    keys: Arc<dyn KeyStore>,
}

impl LocalDbs {
    /// Databases in `root`, their keys in `keys` (tests: a temporary
    /// folder and [`MemoryKeys`]).
    #[must_use]
    pub fn at(root: impl Into<PathBuf>, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            root: root.into(),
            keys,
        }
    }

    /// The app's: `local/` in its state folder ([`Prefs::app`]), keys in
    /// the OS keychain. `None` without a home folder.
    #[must_use]
    pub fn app() -> Option<Self> {
        let prefs = Prefs::app()?;
        Some(Self::at(
            prefs.dir().join(FOLDER),
            Arc::new(KeychainKeys::for_this_build()),
        ))
    }

    /// Opens `principal`'s database at `server`, making it (and its key)
    /// the first time, and brings its schema up to date.
    ///
    /// # Errors
    /// See [`DbError`]. A failure never changes or deletes a database that
    /// is there.
    pub fn open(&self, server: &str, principal: &str) -> Result<LocalDb, DbError> {
        self.open_with(server, principal, migrations::MIGRATIONS)
    }

    /// [`LocalDbs::open`], asking the keychain again ([`KEY_ASKS`] more
    /// times, [`KEY_ASK_WAIT`] apart) when it doesn't give the key of a
    /// database that is there: a keychain that answers late (just
    /// unlocked, busy) isn't a lost key. Whatever still fails is left as
    /// it is, never wiped (G84): the person decides
    /// ([`LocalDbs::start_over`]).
    ///
    /// # Errors
    /// See [`DbError`]; [`DbError::is_lost`] says it can never be read.
    pub fn open_kept(&self, server: &str, principal: &str) -> Result<LocalDb, DbError> {
        self.open_kept_waiting(server, principal, KEY_ASK_WAIT)
    }

    /// [`LocalDbs::open_kept`], waiting `wait` between asks (tests: none).
    fn open_kept_waiting(
        &self,
        server: &str,
        principal: &str,
        wait: std::time::Duration,
    ) -> Result<LocalDb, DbError> {
        let mut asked = 0;
        loop {
            match self.open(server, principal) {
                Err(DbError::KeyLost) if asked < KEY_ASKS => {
                    asked += 1;
                    std::thread::sleep(wait);
                }
                done => return done,
            }
        }
    }

    /// Starts `principal`'s database at `server` again, empty: what is
    /// there (one that can never be read) is wiped, then a new one made.
    /// Only when the person chooses it.
    ///
    /// # Errors
    /// See [`DbError`]: wiping or making it failed.
    pub fn start_over(&self, server: &str, principal: &str) -> Result<LocalDb, DbError> {
        self.wipe(server, principal)?;
        self.open(server, principal)
    }

    /// [`LocalDbs::open`] with these migration steps (tests try older and
    /// newer schemas).
    fn open_with(&self, server: &str, principal: &str, steps: &[&str]) -> Result<LocalDb, DbError> {
        let name = name_for(server, principal);
        let dir = self.root.join(&name);
        let file = dir.join(open::FILE);
        let key = if file.try_exists().map_err(io)? {
            let key = self.keys.load(&name)?.ok_or(DbError::KeyLost)?;
            open::tighten(&dir, &file).map_err(io)?;
            key
        } else {
            let key = DbKey::random().ok_or_else(|| DbError::Io("no randomness".into()))?;
            // Kept before the file exists: never a database without its key.
            self.keys.save(&name, &key)?;
            open::create(&dir, &file).map_err(io)?;
            key
        };
        let conn = open::connect(&file, &key, steps)?;
        Ok(LocalDb::new(
            conn,
            self.root.clone(),
            name,
            self.keys.clone(),
        ))
    }

    /// Deletes `principal`'s database at `server` and its key (signed out,
    /// or the session was revoked). Nothing there is fine. Close it first
    /// (or wipe it through `LocalStore::wipe`).
    ///
    /// # Errors
    /// The key or the files couldn't be deleted (both are tried).
    pub fn wipe(&self, server: &str, principal: &str) -> Result<(), DbError> {
        wipe(&*self.keys, &self.root, &name_for(server, principal))
    }

    /// Deletes every account's database at `server` and their keys
    /// (nobody is signed in there; other servers' stay). Folders that
    /// aren't databases are left alone, and so are databases whose key is
    /// gone from the keychain (G84): nobody can read them, and they may
    /// hold sends not gone out; the person is asked at their next sign-in.
    ///
    /// # Errors
    /// The first that couldn't be deleted; the rest are still tried.
    pub fn wipe_server(&self, server: &str) -> Result<(), DbError> {
        let prefix = server_part(server);
        self.wipe_where(|name| {
            name.starts_with(&prefix) && !matches!(self.keys.load(name), Ok(None))
        })
    }

    /// Deletes every account's database here and their keys (signing out
    /// when it isn't known whose they are). Folders that aren't databases
    /// are left alone.
    ///
    /// # Errors
    /// The first that couldn't be deleted; the rest are still tried.
    pub fn wipe_all(&self) -> Result<(), DbError> {
        self.wipe_where(|_| true)
    }

    /// Deletes the databases whose names `which` picks.
    fn wipe_where(&self, which: impl Fn(&str) -> bool) -> Result<(), DbError> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io(e)),
        };
        let mut first = Ok(());
        for entry in entries {
            let name = match entry {
                Ok(entry) => entry.file_name(),
                Err(e) => {
                    first = first.and(Err(io(e)));
                    continue;
                }
            };
            if let Some(name) = name.to_str().filter(|n| is_name(n) && which(n)) {
                first = first.and(wipe(&*self.keys, &self.root, name));
            }
        }
        first
    }
}

/// Deletes database `name` in `root`: its key first, so whatever deleting
/// its files leaves can never be read again, then its folder (the file and
/// SQLite's journal beside it).
fn wipe(keys: &dyn KeyStore, root: &Path, name: &str) -> Result<(), DbError> {
    let key = keys.delete(name).map_err(DbError::from);
    let files = match std::fs::remove_dir_all(root.join(name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
        _ => Ok(()),
    };
    key.and(files)
}

/// The name of `principal`'s database at `server`: its folder, and its
/// key's entry in the keychain. 32 hex digits: FNV-1a (64 bits) over the
/// server's address ([`server_part`], so a server's databases can be found
/// together), then over the address and the person's id. The same in every
/// build (the folder must be found again), safe in any path, and saying
/// neither who nor where.
fn name_for(server: &str, principal: &str) -> String {
    let server = server.trim_end_matches('/');
    let person = fnv(server.bytes().chain([0_u8]).chain(principal.bytes()));
    format!("{}{person:016x}", server_part(server))
}

/// The first half of every name at `server`.
fn server_part(server: &str) -> String {
    format!("{:016x}", fnv(server.trim_end_matches('/').bytes()))
}

/// FNV-1a, 64 bits.
fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    bytes.fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}

/// Whether `name` is one [`name_for`] makes.
fn is_name(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cipher;
#[cfg(test)]
mod tests_migrations;
#[cfg(test)]
mod tests_writer;
