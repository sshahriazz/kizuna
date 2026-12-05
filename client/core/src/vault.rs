//! Where the session is kept between runs (slice 3.1, ADR 027): the OS
//! keychain (macOS Keychain, Windows Credential Manager, Linux Secret
//! Service), one entry per server. Never a file, never a log.

use std::collections::HashMap;
use std::sync::Mutex;

use kizuna_contract_identity::Principal;
use serde::{Deserialize, Serialize};

/// A signed-in session, as kept.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSession {
    /// Secret.
    pub token: String,
    pub session_id: String,
    pub device_id: String,
    /// Who it is, for showing before the server answers.
    pub principal: Principal,
}

impl std::fmt::Debug for StoredSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredSession")
            .field("token", &"<secret>")
            .field("session_id", &self.session_id)
            .field("device_id", &self.device_id)
            .field("principal", &self.principal)
            .finish()
    }
}

/// Keeps one session per server.
pub trait Vault: Send + Sync {
    /// The session for `server`, if one is kept.
    ///
    /// # Errors
    /// The keychain can't be read (locked, refused).
    fn load(&self, server: &str) -> Result<Option<StoredSession>, String>;
    /// # Errors
    /// The keychain can't be written.
    fn save(&self, server: &str, session: &StoredSession) -> Result<(), String>;
    /// Forgets it (signing out). Nothing kept is fine.
    ///
    /// # Errors
    /// The keychain can't be written.
    fn delete(&self, server: &str) -> Result<(), String>;
    /// This device's id at `server` (kept past signing out, so signing in
    /// again is the same device in the person's session list).
    fn device(&self, server: &str) -> Option<String>;
    fn set_device(&self, server: &str, device_id: &str);
}

/// The OS keychain, under this build's name ("Kizuna", "Kizuna Dev").
pub struct Keychain {
    service: String,
}

impl Keychain {
    #[must_use]
    pub fn for_this_build() -> Self {
        let service = match kizuna_build_info::CHANNEL {
            "prod" | "" => "Kizuna".to_owned(),
            channel => format!("Kizuna {}{}", channel[..1].to_uppercase(), &channel[1..]),
        };
        Self { service }
    }

    fn entry(&self, server: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, server.trim_end_matches('/'))
            .map_err(|e| format!("keychain: {e}"))
    }

    fn device_entry(&self, server: &str) -> Option<keyring::Entry> {
        keyring::Entry::new(
            &format!("{} device", self.service),
            server.trim_end_matches('/'),
        )
        .ok()
    }
}

impl Vault for Keychain {
    fn load(&self, server: &str) -> Result<Option<StoredSession>, String> {
        match self.entry(server)?.get_password() {
            Ok(json) => Ok(serde_json::from_str(&json).ok()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("keychain: {e}")),
        }
    }

    fn save(&self, server: &str, session: &StoredSession) -> Result<(), String> {
        let json = serde_json::to_string(session).map_err(|e| format!("keychain: {e}"))?;
        self.entry(server)?
            .set_password(&json)
            .map_err(|e| format!("keychain: {e}"))
    }

    fn delete(&self, server: &str) -> Result<(), String> {
        match self.entry(server)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("keychain: {e}")),
        }
    }

    fn device(&self, server: &str) -> Option<String> {
        self.device_entry(server)?.get_password().ok()
    }

    fn set_device(&self, server: &str, device_id: &str) {
        if let Some(entry) = self.device_entry(server) {
            let _ = entry.set_password(device_id);
        }
    }
}

/// Kept in memory only (tests; a keychain that can't be used).
#[derive(Default)]
pub struct MemoryVault {
    sessions: Mutex<HashMap<String, StoredSession>>,
    devices: Mutex<HashMap<String, String>>,
}

impl Vault for MemoryVault {
    fn load(&self, server: &str) -> Result<Option<StoredSession>, String> {
        Ok(self
            .sessions
            .lock()
            .map_err(|e| e.to_string())?
            .get(server)
            .cloned())
    }

    fn save(&self, server: &str, session: &StoredSession) -> Result<(), String> {
        self.sessions
            .lock()
            .map_err(|e| e.to_string())?
            .insert(server.to_owned(), session.clone());
        Ok(())
    }

    fn delete(&self, server: &str) -> Result<(), String> {
        self.sessions
            .lock()
            .map_err(|e| e.to_string())?
            .remove(server);
        Ok(())
    }

    fn device(&self, server: &str) -> Option<String> {
        self.devices.lock().ok()?.get(server).cloned()
    }

    fn set_device(&self, server: &str, device_id: &str) {
        if let Ok(mut devices) = self.devices.lock() {
            devices.insert(server.to_owned(), device_id.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_never_shows_in_debug_output() {
        let session = StoredSession {
            token: "kzs_secret".into(),
            session_id: "s".into(),
            device_id: "d".into(),
            principal: Principal {
                id: "p".into(),
                username: "polash".into(),
                username_confirmed: true,
                display_name: "Polash".into(),
            },
        };
        assert!(!format!("{session:?}").contains("kzs_secret"));
        let vault = MemoryVault::default();
        vault.save("https://a", &session).unwrap();
        assert_eq!(vault.load("https://a").unwrap(), Some(session));
        vault.delete("https://a").unwrap();
        vault.delete("https://a").unwrap();
        assert_eq!(vault.load("https://a").unwrap(), None);
    }
}
