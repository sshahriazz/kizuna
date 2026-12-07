//! Deleting a person's account at the identity server (slice 14.2): the
//! last step of their erasure, so their sign-in, email address and name
//! leave ZITADEL too.
//!
//! ZITADEL: the user API's `DeleteUser` (the user's state becomes
//! deleted; it can't sign in and is no longer found). kizuna's service
//! user needs the right to delete users (`user.delete`, e.g. the org's
//! `ORG_USER_MANAGER` role); while it is read-only the answer is
//! [`AccountGone::NotAllowed`] and the account is left as it is (the
//! erasure goes on without it). An account already gone counts as deleted.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use super::{FakeDirectory, TIMEOUT, ZitadelDirectory};

/// What became of an account asked to be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountGone {
    /// Deleted (or not there any more).
    Deleted,
    /// The identity server refused: kizuna may not delete accounts.
    NotAllowed,
}

/// `Err`: not known now (the server is down); try again later.
pub type DeleteFuture<'a> = Pin<Box<dyn Future<Output = Result<AccountGone, String>> + Send + 'a>>;

impl ZitadelDirectory {
    pub(super) async fn delete_user(&self, subject: &str) -> Result<AccountGone, String> {
        let token = self.access_token().await?;
        let answer = self
            .http
            .post(format!(
                "{}/zitadel.user.v2.UserService/DeleteUser",
                self.issuer
            ))
            .bearer_auth(token)
            .header("connect-protocol-version", "1")
            .json(&serde_json::json!({ "userId": subject }))
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("DeleteUser: {e}"))?;
        if answer.status() == reqwest::StatusCode::UNAUTHORIZED {
            self.forget_token();
        }
        gone(answer.status())
    }
}

/// The answer's meaning.
fn gone(status: reqwest::StatusCode) -> Result<AccountGone, String> {
    use reqwest::StatusCode;
    match status {
        s if s.is_success() => Ok(AccountGone::Deleted),
        StatusCode::NOT_FOUND => Ok(AccountGone::Deleted),
        StatusCode::FORBIDDEN => Ok(AccountGone::NotAllowed),
        s => Err(format!("DeleteUser: HTTP {s}")),
    }
}

impl crate::Identity {
    /// Deletes the accounts `ids` (`(issuer, subject)`, as
    /// [`crate::Store::sign_in_ids`] gives them) at the identity server
    /// kizuna re-checks with. `None` when there is none (fake sign-in, no
    /// service key) or no id is its; `NotAllowed` if any was refused.
    ///
    /// # Errors
    /// The identity server can't be reached; try again later.
    pub async fn delete_accounts(
        &self,
        ids: &[(String, String)],
    ) -> Result<Option<AccountGone>, String> {
        let Some(directory) = self.0.directory.get() else {
            return Ok(None);
        };
        let mut outcome = None;
        for (_, subject) in ids.iter().filter(|(i, _)| *i == self.0.settings.issuer) {
            let one = directory.delete_account(subject).await?;
            if outcome != Some(AccountGone::NotAllowed) {
                outcome = Some(one);
            }
        }
        Ok(outcome)
    }
}

/// The fake's deletions (tests).
#[derive(Default)]
pub(super) struct FakeDeletions {
    deleted: Mutex<Vec<String>>,
    refused: Mutex<bool>,
}

impl FakeDirectory {
    /// Makes deleting accounts refused, as with a read-only service user.
    pub fn refuse_deletes(&self, refused: bool) {
        if let Ok(mut r) = self.deletions.refused.lock() {
            *r = refused;
        }
    }

    /// The accounts deleted so far.
    #[must_use]
    pub fn deleted(&self) -> Vec<String> {
        self.deletions
            .deleted
            .lock()
            .map(|d| d.clone())
            .unwrap_or_default()
    }

    pub(super) fn delete_one(&self, subject: &str) -> Result<AccountGone, String> {
        if self.is_down() {
            return Err("the fake directory is down".to_owned());
        }
        if self.deletions.refused.lock().map(|r| *r).unwrap_or(false) {
            return Ok(AccountGone::NotAllowed);
        }
        if let Ok(mut off) = self.off.lock() {
            off.insert(subject.to_owned());
        }
        if let Ok(mut d) = self.deletions.deleted.lock() {
            d.push(subject.to_owned());
        }
        Ok(AccountGone::Deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::StatusCode;

    #[test]
    fn answers_mean_deleted_refused_or_try_again() {
        assert_eq!(gone(StatusCode::OK), Ok(AccountGone::Deleted));
        assert_eq!(gone(StatusCode::NOT_FOUND), Ok(AccountGone::Deleted));
        assert_eq!(gone(StatusCode::FORBIDDEN), Ok(AccountGone::NotAllowed));
        assert!(gone(StatusCode::SERVICE_UNAVAILABLE).is_err());
        assert!(gone(StatusCode::UNAUTHORIZED).is_err());
    }
}
