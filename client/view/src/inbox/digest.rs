//! The email digest (13.4; the sample's Settings → Notifications, "Email"): how often a
//! summary of what you missed comes by email, Never, Daily or Weekly (never until chosen,
//! the contract's default). Chosen in a select; applied at once and synced.
//!
//! - **Topics:** [`Topic::NotificationPrefs`] only.

use kizuna_client_core::backend::{EmailDigest, NotificationPrefs};
use kizuna_client_engine::{Engine, Topic};

use super::words;
use crate::ViewModel;

/// The choices, in the select's order.
pub const CHOICES: [EmailDigest; 3] = [EmailDigest::Never, EmailDigest::Daily, EmailDigest::Weekly];

/// A choice's name.
#[must_use]
pub const fn label(digest: EmailDigest) -> &'static str {
    match digest {
        EmailDigest::Never => words::DIGEST_NEVER,
        EmailDigest::Daily => words::DIGEST_DAILY,
        EmailDigest::Weekly => words::DIGEST_WEEKLY,
    }
}

/// The digest as the select shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestModel {
    pub chosen: EmailDigest,
    /// Its place in [`CHOICES`].
    pub index: usize,
    /// The preferences have come (until then it shows Never, the default).
    pub loaded: bool,
}

impl ViewModel for DigestModel {
    type Args = ();

    fn topics(_engine: &Engine, (): &Self::Args) -> Vec<Topic> {
        vec![Topic::NotificationPrefs]
    }

    fn build(engine: &Engine, (): &Self::Args) -> Self {
        let store = engine.notifications();
        let chosen = store.prefs().digest.unwrap_or(EmailDigest::Never);
        Self {
            chosen,
            index: CHOICES.iter().position(|c| *c == chosen).unwrap_or(0),
            loaded: store.prefs_loaded(),
        }
    }
}

/// The change that makes the digest `digest`.
#[must_use]
pub fn change(digest: EmailDigest) -> NotificationPrefs {
    NotificationPrefs {
        digest: Some(digest),
        ..NotificationPrefs::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_has_its_place_and_name() {
        for (i, digest) in CHOICES.into_iter().enumerate() {
            assert_eq!(CHOICES.iter().position(|c| *c == digest), Some(i));
            assert!(!label(digest).is_empty());
        }
        assert_eq!(change(EmailDigest::Daily).digest, Some(EmailDigest::Daily));
        assert!(change(EmailDigest::Daily).levels.is_empty(), "nothing else");
    }
}
