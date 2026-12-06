//! Writing the audit log (slice 3.5; docs/03 §5.10) and checking it:
//!
//! - [`Audited`]: the gateway's session listener with the audit log in
//!   front. A sign-in (from a new device or not) and a session ending are
//!   recorded, then shown at once on the person's other sessions
//!   (`audit.event_recorded`).
//! - [`IdpLoop`]: the identity server's own events (failed sign-ins there,
//!   passwords, passkeys and two-step methods changed), read every minute
//!   from where the last read stopped and written once each.
//! - [`verify`]: `kizuna audit verify`, every chain hashed again.
//!
//! The listener is told after the identity module commits, so a sign-in
//! is recorded just after it (in its own transaction); one the database
//! refuses is logged as an error, and the sign-in stands.

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_audit as contract;
use kizuna_contract_identity::sessions::Session;
use kizuna_kernel::{LongLived, Pace};
use kizuna_module_audit::{Audit, NewEvent, Outcome, Recorded, Row, Source};
use kizuna_module_identity::{Ended, EventQuery, Identity, SessionEnd, SessionListener};
use prost::Message as _;
use uuid::Uuid;

use crate::gateway::registry::{Push, Sessions};
use crate::workspaces::audit::event_of;

/// The identity server's events kizuna records: its type there, the
/// action, how it ended, and what the person is shown.
pub const IDP_EVENTS: [(&str, &str, Outcome, &str); 12] = [
    (
        "user.human.password.check.failed",
        contract::SIGN_IN_FAILED,
        Outcome::Denied,
        "Wrong password",
    ),
    (
        "user.human.passwordless.token.check.failed",
        contract::SIGN_IN_FAILED,
        Outcome::Denied,
        "Passkey not accepted",
    ),
    (
        "user.human.mfa.otp.check.failed",
        contract::SIGN_IN_FAILED,
        Outcome::Denied,
        "Wrong authenticator code",
    ),
    (
        "user.human.mfa.u2f.token.check.failed",
        contract::SIGN_IN_FAILED,
        Outcome::Denied,
        "Security key not accepted",
    ),
    (
        "user.human.password.changed",
        contract::PASSWORD_CHANGED,
        Outcome::Success,
        "",
    ),
    (
        "user.human.passwordless.token.verified",
        contract::PASSKEY_ADDED,
        Outcome::Success,
        "",
    ),
    (
        "user.human.passwordless.token.removed",
        contract::PASSKEY_REMOVED,
        Outcome::Success,
        "",
    ),
    (
        "user.human.mfa.otp.verified",
        contract::TWO_STEP_ADDED,
        Outcome::Success,
        "Authenticator app",
    ),
    (
        "user.human.mfa.otp.removed",
        contract::TWO_STEP_REMOVED,
        Outcome::Success,
        "Authenticator app",
    ),
    (
        "user.human.mfa.u2f.token.verified",
        contract::TWO_STEP_ADDED,
        Outcome::Success,
        "Security key",
    ),
    (
        "user.human.mfa.u2f.token.removed",
        contract::TWO_STEP_REMOVED,
        Outcome::Success,
        "Security key",
    ),
    (
        "user.human.mfa.otp.sms.check.failed",
        contract::SIGN_IN_FAILED,
        Outcome::Denied,
        "Wrong text message code",
    ),
];

/// The facts kept with an event (never message content).
fn facts(device: &str, detail: &str) -> String {
    serde_json::json!({ "device": device, "detail": detail }).to_string()
}

/// A sign-in's facts: the device, what it runs, and where (slice 3.7).
fn sign_in_facts(session: &Session) -> String {
    serde_json::json!({
        "device": session.device_name,
        "detail": format!("{} · {}", session.platform().label(), session.app_version),
        "place": session.place,
    })
    .to_string()
}

/// What a person is shown for a session ending; `None`: not recorded.
fn ended_detail(why: SessionEnd) -> Option<&'static str> {
    match why {
        SessionEnd::Revoked => Some("Signed out"),
        SessionEnd::Expired => Some("Expired"),
        SessionEnd::AccountDisabled => Some("Account suspended"),
        SessionEnd::Unknown => None,
    }
}

/// Tells `principal`'s sessions about `row`, except the session it is
/// about (it signed in, or it is gone).
fn announce(sessions: &Sessions, principal: Uuid, row: &Row) {
    let push = Push::new(
        contract::EVENT_RECORDED,
        contract::EventRecorded {
            event: Some(event_of(row)),
        }
        .encode_to_vec(),
    );
    sessions.push_to(principal, row.target.unwrap_or_else(Uuid::nil), &push);
}

/// `event` as it reads back once written.
fn row_of(event: &NewEvent<'_>, done: &Recorded) -> Row {
    Row {
        id: done.id,
        occurred_at_ms: done.occurred_at_ms,
        action: event.action.to_owned(),
        source: event.source.as_str().to_owned(),
        count: event.count,
        details: event.details.to_owned(),
        target: event.target.map(|(_, t)| t),
    }
}

/// Records `event` and tells its person; a failure is logged.
async fn record(audit: &Audit, sessions: &Sessions, event: NewEvent<'_>) {
    match audit.record_now(&event).await {
        Ok(Some(done)) => {
            if let Some(actor) = event.actor {
                announce(sessions, actor, &row_of(&event, &done));
            }
        }
        Ok(None) => {}
        Err(err) => {
            tracing::error!(error = %err, action = event.action, "audit event not recorded")
        }
    }
}

/// The gateway's session listener, recording as it goes.
pub struct Audited {
    sessions: Sessions,
    audit: Audit,
}

impl Audited {
    #[must_use]
    pub fn new(sessions: Sessions, audit: Audit) -> Arc<Self> {
        Arc::new(Self { sessions, audit })
    }
}

impl SessionListener for Audited {
    fn opened(&self, principal: Uuid, session: &Session, new_device: bool) {
        self.sessions.opened(principal, session, new_device);
        let (audit, sessions) = (self.audit.clone(), self.sessions.clone());
        let target = Uuid::from_slice(&session.id).ok();
        let details = sign_in_facts(session);
        tokio::spawn(async move {
            let action = if new_device {
                contract::SIGNED_IN_NEW_DEVICE
            } else {
                contract::SIGNED_IN
            };
            let event = NewEvent {
                target: target.map(|t| ("session", t)),
                ..NewEvent::own(principal, action, &details)
            };
            record(&audit, &sessions, event).await;
        });
    }

    fn ended(&self, ended: &[Ended], why: SessionEnd) {
        self.sessions.ended(ended, why);
        let Some(detail) = ended_detail(why) else {
            return;
        };
        let (audit, sessions) = (self.audit.clone(), self.sessions.clone());
        let ended = ended.to_vec();
        tokio::spawn(async move {
            let details = facts("", detail);
            for end in ended {
                let event = NewEvent {
                    target: Some(("session", end.session_id)),
                    ..NewEvent::own(end.principal_id, contract::SESSION_ENDED, &details)
                };
                record(&audit, &sessions, event).await;
            }
        });
    }
}

/// How often the identity server's events are read.
const IDP_INTERVAL: Duration = Duration::from_secs(60);
/// Events read at once (sooner again while batches come back full).
const IDP_BATCH: u32 = 500;

/// The identity server's events, read into the audit log (slice 3.5).
/// Every node may run it: each event is written once (by its id there),
/// and the cursor only moves forward with what was written.
#[derive(Clone)]
pub struct IdpLoop {
    pub identity: Identity,
    pub audit: Audit,
    pub sessions: Sessions,
}

impl IdpLoop {
    /// One read: how many events came back (`None`: nothing to read from).
    ///
    /// # Errors
    /// The identity server or the database didn't answer.
    pub async fn read_once(&self) -> Result<Option<usize>, String> {
        let issuer = self.identity.issuer().to_owned();
        let from = self
            .audit
            .idp_cursor(&issuer, contract::SECURITY_DAYS)
            .await
            .map_err(|e| e.to_string())?;
        let types: Vec<&str> = IDP_EVENTS.iter().map(|(t, ..)| *t).collect();
        let Some(events) = self
            .identity
            .security_events(EventQuery {
                event_types: &types,
                from: Some(&from),
                limit: IDP_BATCH,
            })
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let Some(last) = events.last().map(|(e, _)| e.at.clone()) else {
            return Ok(Some(0));
        };
        let mut tx = self.audit.pool().begin().await.map_err(|e| e.to_string())?;
        let mut written = Vec::new();
        for (e, who) in &events {
            // Someone who never signed in to kizuna has nothing to show it on.
            let Some(who) = *who else { continue };
            let Some((_, action, outcome, detail)) =
                IDP_EVENTS.iter().find(|(t, ..)| *t == e.event_type)
            else {
                continue;
            };
            let external = format!("idp:{}", e.id);
            let details = facts("", detail);
            let event = NewEvent {
                occurred_at: Some(&e.at),
                outcome: *outcome,
                source: Source::Idp,
                external_id: Some(&external),
                ..NewEvent::own(who, action, &details)
            };
            if let Some(done) = Audit::record(&mut tx, &event)
                .await
                .map_err(|e| e.to_string())?
            {
                written.push((who, row_of(&event, &done)));
            }
        }
        Audit::set_idp_cursor(&mut tx, &issuer, &last)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        for (who, row) in &written {
            announce(&self.sessions, *who, row);
        }
        if !written.is_empty() {
            tracing::info!(events = written.len(), "identity server events recorded");
        }
        Ok(Some(events.len()))
    }
}

impl LongLived for IdpLoop {
    async fn step(&mut self) -> Pace {
        match self.read_once().await {
            Ok(Some(n)) if n >= IDP_BATCH as usize => Pace::After(Duration::from_secs(1)),
            Ok(_) => Pace::After(IDP_INTERVAL),
            Err(err) => {
                tracing::warn!(error = %err, "identity server events not read; trying again later");
                Pace::After(IDP_INTERVAL)
            }
        }
    }
}

/// `kizuna audit verify`: every chain read in order and hashed again.
/// `Ok(false)`: one doesn't hold (said where).
///
/// # Errors
/// The database can't be read.
pub async fn verify(audit: &Audit) -> anyhow::Result<bool> {
    let mut held = true;
    let mut events = 0;
    for stream in 0..kizuna_module_audit::STREAMS {
        match audit.verify(stream).await? {
            Ok(v) => events += v.events,
            Err(broken) => {
                held = false;
                println!(
                    "stream {}: broken at {}: {}",
                    broken.stream, broken.chain_seq, broken.why
                );
            }
        }
    }
    if held {
        println!(
            "audit log ok: {events} events in {} chains",
            kizuna_module_audit::STREAMS
        );
    }
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_server_events_map_to_listed_actions_once() {
        let mut seen = std::collections::HashSet::new();
        for (t, action, outcome, _) in IDP_EVENTS {
            assert!(seen.insert(t), "{t} twice");
            assert!(t.starts_with("user.human."), "{t}");
            assert_ne!(
                contract::kind_of(action),
                contract::SecurityKind::Unspecified
            );
            let failed = action == contract::SIGN_IN_FAILED;
            assert_eq!(outcome == Outcome::Denied, failed, "{t}");
        }
    }

    #[test]
    fn facts_are_escaped_json_and_unknown_endings_unrecorded() {
        let f = facts("Ada's \"Mac\"", "macOS · 0.1.0");
        let back: serde_json::Value = serde_json::from_str(&f).unwrap();
        assert_eq!(back["device"], "Ada's \"Mac\"");
        assert_eq!(ended_detail(SessionEnd::Unknown), None);
        assert_eq!(ended_detail(SessionEnd::Revoked), Some("Signed out"));
    }
}
