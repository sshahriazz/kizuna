//! People's email addresses, as the identity server keeps them (slice
//! 13.4): kizuna stores none. Asked for when mail goes out (the digest),
//! only verified addresses, never logged.
//!
//! ZITADEL: the user API's `ListUsers` by ids (`human.email.email`,
//! `isVerified`), the same read the re-check makes.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use serde::Deserialize;

use super::{FakeDirectory, ZitadelDirectory};

/// `(subject, address)` for each asked account with a verified address.
pub type EmailsFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<(String, String)>, String>> + Send + 'a>>;

#[derive(Deserialize)]
struct ListAnswer {
    #[serde(default)]
    result: Vec<UserAnswer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserAnswer {
    user_id: String,
    #[serde(default)]
    human: Option<HumanAnswer>,
}

#[derive(Deserialize)]
struct HumanAnswer {
    #[serde(default)]
    email: Option<EmailAnswer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmailAnswer {
    #[serde(default)]
    email: String,
    #[serde(default)]
    is_verified: bool,
}

/// The verified addresses in a `ListUsers` answer.
fn verified(answer: serde_json::Value) -> Result<Vec<(String, String)>, String> {
    let listed: ListAnswer =
        serde_json::from_value(answer).map_err(|e| format!("ListUsers answer: {e}"))?;
    Ok(listed
        .result
        .into_iter()
        .filter_map(|u| {
            let email = u.human?.email?;
            (email.is_verified && !email.email.is_empty()).then_some((u.user_id, email.email))
        })
        .collect())
}

impl ZitadelDirectory {
    pub(super) async fn addresses(
        &self,
        subjects: &[String],
    ) -> Result<Vec<(String, String)>, String> {
        if subjects.is_empty() {
            return Ok(Vec::new());
        }
        let limit = u32::try_from(subjects.len()).unwrap_or(u32::MAX);
        let listed = self
            .call(
                "ListUsers",
                &serde_json::json!({
                    "query": { "limit": limit },
                    "queries": [{ "inUserIdsQuery": { "userIds": subjects } }],
                }),
            )
            .await?
            .ok_or("ListUsers: not found")?;
        verified(listed)
    }
}

/// The fake's addresses (tests).
#[derive(Default)]
pub(super) struct FakeEmails(Mutex<HashMap<String, String>>);

impl FakeDirectory {
    /// Gives `subject` a verified address (tests).
    pub fn set_email(&self, subject: &str, address: &str) {
        if let Ok(mut all) = self.emails.0.lock() {
            all.insert(subject.to_owned(), address.to_owned());
        }
    }

    pub(super) fn read_emails(&self, subjects: &[String]) -> Result<Vec<(String, String)>, String> {
        if self.is_down() {
            return Err("the fake directory is down".to_owned());
        }
        let all = self.emails.0.lock().map_err(|e| e.to_string())?;
        Ok(subjects
            .iter()
            .filter_map(|s| Some((s.clone(), all.get(s)?.clone())))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_addresses_are_used() {
        let answer = serde_json::json!({
            "result": [
                { "userId": "1", "human": { "email": { "email": "a@example.com", "isVerified": true } } },
                { "userId": "2", "human": { "email": { "email": "b@example.com", "isVerified": false } } },
                { "userId": "3", "machine": { "name": "bot" } },
                { "userId": "4", "human": { "email": { "email": "", "isVerified": true } } },
            ]
        });
        assert_eq!(
            verified(answer).unwrap(),
            [("1".to_owned(), "a@example.com".to_owned())]
        );
        assert!(verified(serde_json::json!({})).unwrap().is_empty());
    }
}
