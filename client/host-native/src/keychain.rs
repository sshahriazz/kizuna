//! The session kept in the OS keychain (slice 3.1, ADR 027): macOS
//! Keychain, Windows Credential Manager, Linux Secret Service, one entry
//! per server. Never a file, never a log. The [`Vault`] trait and the
//! in-memory vault are `kizuna_client_core::vault`.

use kizuna_client_core::vault::{StoredSession, Vault};

/// The OS keychain, under this build's name ("Kizuna", "Kizuna Dev").
pub struct Keychain {
    service: String,
}

/// The keychain's service name for release `channel` (the local
/// databases' keys go under it too, `local_db`).
pub(crate) fn service_for(channel: &str) -> String {
    match channel {
        "prod" | "" => "Kizuna".to_owned(),
        channel => format!("Kizuna {}{}", channel[..1].to_uppercase(), &channel[1..]),
    }
}

impl Keychain {
    #[must_use]
    pub fn for_this_build() -> Self {
        Self {
            service: service_for(kizuna_build_info::CHANNEL),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_release_channel_has_its_own_keychain_name() {
        assert_eq!(service_for(""), "Kizuna");
        assert_eq!(service_for("prod"), "Kizuna");
        assert_eq!(service_for("dev"), "Kizuna Dev");
    }
}
