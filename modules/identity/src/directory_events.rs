//! The identity server's own record of what happened to accounts (slice
//! 3.5): sign-ins that failed there, passwords changed, passkeys and
//! two-step methods added or removed. kizuna reads it to show people their
//! security activity; the app decides which event types matter and what
//! they mean (this module only fetches).
//!
//! ZITADEL: its event API (`POST /admin/v1/events/_search`, read-only with
//! IAM_OWNER_VIEWER), oldest first from a time. An event is named by its
//! account and its place in that account's history, so one read twice is
//! still one event.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use serde::Deserialize;

use super::{FakeDirectory, ZitadelDirectory};

/// An event from the identity server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdpEvent {
    /// Unique at the identity server: `{account}:{sequence}`.
    pub id: String,
    /// The account (the identity server's user id).
    pub subject: String,
    /// The identity server's event type.
    pub event_type: String,
    /// When, as the identity server wrote it (RFC 3339).
    pub at: String,
}

/// What to read.
#[derive(Debug, Clone, Copy)]
pub struct EventQuery<'a> {
    pub event_types: &'a [&'a str],
    /// From this time (RFC 3339, inclusive); `None`: from the start.
    pub from: Option<&'a str>,
    pub limit: u32,
}

pub type EventsFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<IdpEvent>, String>> + Send + 'a>>;

#[derive(Deserialize)]
struct EventsAnswer {
    #[serde(default)]
    events: Vec<EventAnswer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventAnswer {
    aggregate: AggregateAnswer,
    /// A number, or a string (64-bit numbers in JSON).
    sequence: serde_json::Value,
    creation_date: String,
    #[serde(rename = "type")]
    kind: TypeAnswer,
}

#[derive(Deserialize)]
struct AggregateAnswer {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename = "type")]
struct TypeAnswer {
    #[serde(rename = "type")]
    name: String,
}

/// The events in `answer` (anything without an account or a place is
/// skipped: it can't be named).
fn parse(answer: serde_json::Value) -> Result<Vec<IdpEvent>, String> {
    let answer: EventsAnswer =
        serde_json::from_value(answer).map_err(|e| format!("ListEvents answer: {e}"))?;
    Ok(answer
        .events
        .into_iter()
        .filter_map(|e| {
            let seq = match &e.sequence {
                serde_json::Value::Number(n) => n.as_u64(),
                serde_json::Value::String(s) => s.parse().ok(),
                _ => None,
            }?;
            (!e.aggregate.id.is_empty()).then(|| IdpEvent {
                id: format!("{}:{seq}", e.aggregate.id),
                subject: e.aggregate.id,
                event_type: e.kind.name,
                at: e.creation_date,
            })
        })
        .collect())
}

impl ZitadelDirectory {
    pub(super) async fn events(&self, query: EventQuery<'_>) -> Result<Vec<IdpEvent>, String> {
        let token = self.access_token().await?;
        let mut body = serde_json::json!({
            "asc": true,
            "limit": query.limit,
            "eventTypes": query.event_types,
        });
        if let Some(from) = query.from {
            body["from"] = serde_json::Value::from(from);
        }
        let answer = self
            .http
            .post(format!("{}/admin/v1/events/_search", self.issuer))
            .bearer_auth(token)
            .json(&body)
            .timeout(super::TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("ListEvents: {e}"))?;
        let status = answer.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            self.forget_token();
        }
        if !status.is_success() {
            return Err(format!("ListEvents: HTTP {status}"));
        }
        parse(
            answer
                .json()
                .await
                .map_err(|e| format!("ListEvents answer: {e}"))?,
        )
    }
}

/// The fake directory's event log.
#[derive(Default)]
pub(super) struct FakeEvents(Mutex<Vec<IdpEvent>>);

impl FakeDirectory {
    /// Adds an event to the identity server's log (tests).
    pub fn happened(&self, subject: &str, event_type: &str, at: &str) {
        if let Ok(mut log) = self.events.0.lock() {
            let seq = log.len() + 1;
            log.push(IdpEvent {
                id: format!("{subject}:{seq}"),
                subject: subject.to_owned(),
                event_type: event_type.to_owned(),
                at: at.to_owned(),
            });
        }
    }

    pub(super) fn read_events(&self, query: EventQuery<'_>) -> Result<Vec<IdpEvent>, String> {
        if self.is_down() {
            return Err("the fake directory is down".to_owned());
        }
        let log = self.events.0.lock().map_err(|e| e.to_string())?;
        // RFC 3339 in UTC with the same precision sorts as text.
        let mut found: Vec<IdpEvent> = log
            .iter()
            .filter(|e| query.event_types.contains(&e.event_type.as_str()))
            .filter(|e| query.from.is_none_or(|from| e.at.as_str() >= from))
            .cloned()
            .collect();
        found.sort_by(|a, b| a.at.cmp(&b.at));
        found.truncate(usize::try_from(query.limit).unwrap_or(usize::MAX));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_named_by_account_and_place() {
        let answer = serde_json::json!({
            "events": [
                {
                    "editor": { "userId": "u1", "displayName": "Ada", "service": "LOGIN" },
                    "aggregate": { "id": "u1", "type": { "type": "user" }, "resourceOwner": "o" },
                    "sequence": "17",
                    "creationDate": "2026-12-01T10:00:00.5Z",
                    "payload": { "userAgentID": "x" },
                    "type": { "type": "user.human.password.check.failed" }
                },
                {
                    "aggregate": { "id": "u2", "type": { "type": "user" } },
                    "sequence": 3,
                    "creationDate": "2026-12-01T10:00:01Z",
                    "type": { "type": "user.human.password.changed" }
                },
                {
                    "aggregate": { "id": "", "type": { "type": "user" } },
                    "sequence": 4,
                    "creationDate": "2026-12-01T10:00:02Z",
                    "type": { "type": "user.human.password.changed" }
                }
            ]
        });
        assert_eq!(
            parse(answer).unwrap(),
            [
                IdpEvent {
                    id: "u1:17".into(),
                    subject: "u1".into(),
                    event_type: "user.human.password.check.failed".into(),
                    at: "2026-12-01T10:00:00.5Z".into(),
                },
                IdpEvent {
                    id: "u2:3".into(),
                    subject: "u2".into(),
                    event_type: "user.human.password.changed".into(),
                    at: "2026-12-01T10:00:01Z".into(),
                },
            ]
        );
        assert_eq!(parse(serde_json::json!({})).unwrap(), []);
        assert!(parse(serde_json::json!({ "events": 1 })).is_err());
    }

    #[test]
    fn the_fake_log_reads_by_type_from_a_time_in_order() {
        let d = FakeDirectory::default();
        d.happened("u1", "b", "2026-12-01T10:00:02Z");
        d.happened("u1", "a", "2026-12-01T10:00:01Z");
        d.happened("u2", "c", "2026-12-01T10:00:03Z");
        let q = |from, limit| EventQuery {
            event_types: &["a", "b"],
            from,
            limit,
        };
        let ids = |v: Vec<IdpEvent>| v.into_iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(d.read_events(q(None, 10)).unwrap()), ["u1:2", "u1:1"]);
        assert_eq!(ids(d.read_events(q(None, 1)).unwrap()), ["u1:2"]);
        assert_eq!(
            ids(d.read_events(q(Some("2026-12-01T10:00:02Z"), 10)).unwrap()),
            ["u1:1"]
        );
        d.set_down(true);
        assert!(d.read_events(q(None, 10)).is_err());
    }
}
