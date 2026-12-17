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
            Ok(json) => parse(&json).map(Some),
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

/// The session in a keychain entry. One that doesn't read back is an
/// error, not "nobody signed in": the app wipes what is kept for a server
/// nobody is signed in to (O5), and an entry it can't read says nothing
/// about who is. The error names where it failed, never the entry's text
/// (it holds the token).
fn parse(json: &str) -> Result<StoredSession, String> {
    serde_json::from_str(json).map_err(|e| {
        format!(
            "keychain: the saved session doesn't read back ({:?} at line {}, column {})",
            e.classify(),
            e.line(),
            e.column()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_that_doesn_t_read_back_is_an_error_without_its_words() {
        let Err(why) = parse(r#"{"principal":"kzs_secret-token"}"#) else {
            panic!("an error");
        };
        assert!(!why.contains("secret"), "{why}");
        let session = StoredSession {
            token: "t".into(),
            session_id: "s".into(),
            device_id: "d".into(),
            principal: kizuna_client_core::sign_in::Principal {
                id: "p".into(),
                username: "ada".into(),
                username_confirmed: true,
                display_name: "Ada".into(),
            },
        };
        let json = serde_json::to_string(&session).unwrap();
        assert_eq!(parse(&json), Ok(session));
    }

    #[test]
    fn each_release_channel_has_its_own_keychain_name() {
        assert_eq!(service_for(""), "Kizuna");
        assert_eq!(service_for("prod"), "Kizuna");
        assert_eq!(service_for("dev"), "Kizuna Dev");
    }
}
