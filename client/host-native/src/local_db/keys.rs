//! The databases' keys: one random 256-bit key per database, made the
//! first time it opens and kept only in the OS keychain ([`KeychainKeys`]):
//! never in a file, a log or an error. [`KeyStore`] is the small trait in
//! front of it, so tests keep keys in memory ([`MemoryKeys`]) and never
//! touch the real keychain (CI has none).

use std::collections::HashMap;
use std::sync::Mutex;

use crate::keychain::service_for;

/// A key's length: SQLCipher's AES-256.
pub const KEY_BYTES: usize = 32;

/// A database's key. Its `Debug` hides it; it is overwritten with zeros
/// when dropped (best effort: copies the OS or SQLCipher make are theirs to
/// clear, and SQLCipher clears its own).
#[derive(Clone)]
pub struct DbKey([u8; KEY_BYTES]);

impl DbKey {
    /// A new key from the OS's randomness; `None` if it has none to give.
    #[must_use]
    pub fn random() -> Option<Self> {
        let mut bytes = [0; KEY_BYTES];
        getrandom::fill(&mut bytes).ok()?;
        Some(Self(bytes))
    }

    /// A key as kept; `None` unless it is exactly [`KEY_BYTES`] long.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        <[u8; KEY_BYTES]>::try_from(bytes).ok().map(Self)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// SQLCipher's raw-key form, `x'` and 64 hex digits and `'`: the key is
    /// used as it is, with no passphrase stretching (it is random already).
    pub(super) fn raw(&self) -> RawKey {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut raw = [b'\''; RAW_BYTES];
        raw[0] = b'x';
        let (pairs, _) = raw[2..RAW_BYTES - 1].as_chunks_mut::<2>();
        for (pair, &byte) in pairs.iter_mut().zip(&self.0) {
            *pair = [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0F)]];
        }
        RawKey(raw)
    }
}

impl Drop for DbKey {
    fn drop(&mut self) {
        clear(&mut self.0);
    }
}

impl std::fmt::Debug for DbKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DbKey(<secret>)")
    }
}

/// `x'…'`: two, 64 hex digits, one.
const RAW_BYTES: usize = 3 + 2 * KEY_BYTES;

/// [`DbKey::raw`]'s text, cleared when dropped.
pub(super) struct RawKey([u8; RAW_BYTES]);

impl RawKey {
    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for RawKey {
    fn drop(&mut self) {
        clear(&mut self.0);
    }
}

/// Overwrites `bytes` with zeros, in a way the compiler keeps.
pub(super) fn clear(bytes: &mut [u8]) {
    bytes.fill(0);
    let _ = std::hint::black_box(bytes);
}

/// Why a key couldn't be read or kept. Never holds the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// The keychain can't be used now (locked, refused, none on this
    /// computer).
    Unavailable(String),
    /// What the keychain holds under this name isn't a key.
    Damaged,
}

/// Where the databases' keys are kept, by database name.
pub trait KeyStore: Send + Sync {
    /// The key kept under `name`, if any.
    ///
    /// # Errors
    /// The keychain can't be read, or holds something else there.
    fn load(&self, name: &str) -> Result<Option<DbKey>, KeyError>;

    /// Keeps `key` under `name`, replacing any.
    ///
    /// # Errors
    /// The keychain can't be written.
    fn save(&self, name: &str, key: &DbKey) -> Result<(), KeyError>;

    /// Forgets the key under `name` (none kept is fine).
    ///
    /// # Errors
    /// The keychain can't be written.
    fn delete(&self, name: &str) -> Result<(), KeyError>;
}

/// The OS keychain (macOS Keychain, Windows Credential Manager, Linux
/// Secret Service), under this build's name with " database" ("Kizuna
/// database", "Kizuna Dev database"), one entry per database.
pub struct KeychainKeys {
    service: String,
}

impl KeychainKeys {
    #[must_use]
    pub fn for_this_build() -> Self {
        Self::with_service(format!(
            "{} database",
            service_for(kizuna_build_info::CHANNEL)
        ))
    }

    /// Under another service name (the keychain test uses its own).
    #[must_use]
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry, KeyError> {
        keyring::Entry::new(&self.service, name).map_err(unavailable)
    }
}

fn unavailable(e: keyring::Error) -> KeyError {
    KeyError::Unavailable(format!("keychain: {e}"))
}

impl KeyStore for KeychainKeys {
    fn load(&self, name: &str) -> Result<Option<DbKey>, KeyError> {
        match self.entry(name)?.get_secret() {
            Ok(mut bytes) => {
                let key = DbKey::from_bytes(&bytes);
                clear(&mut bytes);
                key.map(Some).ok_or(KeyError::Damaged)
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            // Their text could carry what was found: never shown.
            Err(keyring::Error::BadEncoding(_) | keyring::Error::BadDataFormat(..)) => {
                Err(KeyError::Damaged)
            }
            Err(e) => Err(unavailable(e)),
        }
    }

    fn save(&self, name: &str, key: &DbKey) -> Result<(), KeyError> {
        self.entry(name)?
            .set_secret(key.as_bytes())
            .map_err(unavailable)
    }

    fn delete(&self, name: &str) -> Result<(), KeyError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(unavailable(e)),
        }
    }
}

/// Keys in memory, for tests: gone when dropped, so a database made with
/// them can't be opened by a later run.
#[derive(Default)]
pub struct MemoryKeys {
    keys: Mutex<HashMap<String, DbKey>>,
}

impl MemoryKeys {
    fn keys(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, DbKey>>, KeyError> {
        self.keys
            .lock()
            .map_err(|_| KeyError::Unavailable("memory keys: poisoned".into()))
    }
}

impl KeyStore for MemoryKeys {
    fn load(&self, name: &str) -> Result<Option<DbKey>, KeyError> {
        Ok(self.keys()?.get(name).cloned())
    }

    fn save(&self, name: &str, key: &DbKey) -> Result<(), KeyError> {
        self.keys()?.insert(name.to_owned(), key.clone());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), KeyError> {
        self.keys()?.remove(name);
        Ok(())
    }
}
