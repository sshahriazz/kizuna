//! `[compliance]`: data-subject requests (14.x). The NAME of the secret
//! that keys the erasure ledger's subject hash only; its value comes from
//! the secret sources like any other.
//!
//! ```toml
//! [compliance]
//! subject_key_secret = "KIZUNA_ERASURE_SUBJECT_KEY"  # at least 32 bytes
//! ```
//!
//! Without it, or while the secret named isn't there yet (an operator step
//! in OpenBao), the server still starts: the ledger names people by an
//! unkeyed SHA-256 as before, and a warning says so.

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::{Secret, SecretSource};

/// `[compliance]`, resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComplianceConfig {
    /// Keys the erasure ledger's subject hash (HMAC-SHA256); `None`: the
    /// unkeyed SHA-256.
    pub subject_key: Option<Secret>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct RawCompliance {
    subject_key_secret: Option<String>,
}

/// The shortest subject key kept.
const SUBJECT_KEY_MIN: usize = 32;

impl RawCompliance {
    /// The config, and a warning when the ledger's hash stays unkeyed.
    pub(crate) fn resolve(
        self,
        secrets: &SecretSource,
    ) -> Result<(ComplianceConfig, Option<String>)> {
        let Some(name) = self.subject_key_secret.filter(|n| !n.trim().is_empty()) else {
            return Ok((
                ComplianceConfig::default(),
                Some(
                    "[compliance] subject_key_secret is not set: the erasure ledger names people by an unkeyed hash".to_owned(),
                ),
            ));
        };
        let Ok(key) = secrets.get(&name) else {
            return Ok((
                ComplianceConfig::default(),
                Some(format!(
                    "[compliance] secret `{name}` not found: the erasure ledger names people by an unkeyed hash until it is added"
                )),
            ));
        };
        if key.expose().len() < SUBJECT_KEY_MIN {
            bail!("[compliance] {name} must be at least {SUBJECT_KEY_MIN} bytes");
        }
        Ok((
            ComplianceConfig {
                subject_key: Some(key),
            },
            None,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str) -> RawCompliance {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_subject_key_is_optional_but_never_short() {
        let secrets = SecretSource::from_pairs([
            ("TEST_SUBJECT_KEY", "k".repeat(32)),
            ("TEST_SHORT_SUBJECT_KEY", "short".to_owned()),
        ]);
        let (none, warned) = raw("").resolve(&secrets).unwrap();
        assert_eq!(none, ComplianceConfig::default());
        assert!(warned.is_some());
        let (missing, warned) = raw("subject_key_secret = \"TEST_NO_SUCH_SUBJECT_KEY\"")
            .resolve(&secrets)
            .unwrap();
        assert!(missing.subject_key.is_none(), "still starts");
        assert!(warned.unwrap().contains("TEST_NO_SUCH_SUBJECT_KEY"));
        let (keyed, warned) = raw("subject_key_secret = \"TEST_SUBJECT_KEY\"")
            .resolve(&secrets)
            .unwrap();
        assert_eq!(keyed.subject_key.unwrap().expose().len(), 32);
        assert!(warned.is_none());
        assert!(
            raw("subject_key_secret = \"TEST_SHORT_SUBJECT_KEY\"")
                .resolve(&secrets)
                .is_err()
        );
    }
}
