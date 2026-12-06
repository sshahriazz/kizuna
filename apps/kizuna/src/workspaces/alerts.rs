//! Alerts (slice 13.2; docs/02 §9.12): who should get an OS notification,
//! decided per person by the server; each device then skips the
//! conversation it has open and focused, or all of them when its desktop
//! notifications are off.
//!
//! - **For whom:** whoever the inbox told (a direct mention, a reply to
//!   their message, a reaction to it: [`super::inbox`]) and, in a DM,
//!   everyone but the author for every message. Never the author.
//! - **Unless** they muted the channel, its workspace or everything (one
//!   read for all of a message's candidates), here; can't see the channel
//!   now, or chose do not disturb, at delivery (the gateway knows who is
//!   connected and their presence).

use kizuna_contract_readstate::{self as contract, AlertKind, NotificationKind};
use uuid::Uuid;

use super::{Posted, Workspaces};

fn kind_of(n: &contract::Notification) -> AlertKind {
    match n.kind() {
        NotificationKind::Mention => AlertKind::Mention,
        NotificationKind::Reply => AlertKind::Reply,
        NotificationKind::Reaction => AlertKind::Reaction,
        NotificationKind::Unspecified => AlertKind::Unspecified,
    }
}

/// The alert for an inbox notification `n` (its text opened); `seq` is
/// its message's (0 for a reaction).
#[must_use]
pub fn alert_of(n: &contract::Notification, seq: u64) -> contract::Alert {
    contract::Alert {
        kind: kind_of(n).into(),
        workspace_id: n.workspace_id.clone(),
        channel_id: n.channel_id.clone(),
        message_id: n.message_id.clone(),
        seq,
        actor_id: n.actor_id.clone(),
        emoji: n.emoji.clone(),
        text: n.text.clone(),
        unreadable: n.unreadable,
        notification_id: n.id.clone(),
        created_at_ms: n.created_at_ms,
    }
}

impl Workspaces {
    /// Which of `people` have `channel` (in `workspace`) muted now. A
    /// failed read alerts nobody (logged): better silent than noisy in a
    /// muted channel.
    pub(super) async fn muted(
        &self,
        people: &[Uuid],
        (channel, workspace): (Uuid, Option<Uuid>),
    ) -> Option<Vec<Uuid>> {
        match self.readstate.muted_among(people, channel, workspace).await {
            Ok(muted) => Some(muted),
            Err(e) => {
                tracing::warn!(error = %e, %channel, "mutes not readable: nobody alerted");
                None
            }
        }
    }

    /// The alerts `posted` raises: those it told in the inbox, and in a DM
    /// the `others` (participants but its author); without those who
    /// muted the channel.
    pub(super) async fn post_alerts(
        &self,
        posted: &Posted,
        others: &[Uuid],
    ) -> Vec<(Uuid, contract::Alert)> {
        let seq = posted.message.seq;
        let mut alerts: Vec<(Uuid, contract::Alert)> = posted
            .told
            .iter()
            .map(|(p, n)| (*p, alert_of(n, seq)))
            .collect();
        let m = &posted.message;
        for other in others {
            if alerts.iter().any(|(p, _)| p == other) {
                continue;
            }
            alerts.push((
                *other,
                contract::Alert {
                    kind: AlertKind::DirectMessage.into(),
                    channel_id: m.channel_id.clone(),
                    message_id: m.id.clone(),
                    seq,
                    actor_id: m.author_id.clone(),
                    text: m.body.as_ref().map(|b| b.text.clone()).unwrap_or_default(),
                    created_at_ms: m.created_at_ms,
                    ..contract::Alert::default()
                },
            ));
        }
        if alerts.is_empty() {
            return alerts;
        }
        let people: Vec<Uuid> = alerts.iter().map(|(p, _)| *p).collect();
        let Some(muted) = self
            .muted(&people, (posted.channel, posted.workspace))
            .await
        else {
            return Vec::new();
        };
        alerts.retain(|(p, _)| !muted.contains(p));
        alerts
    }
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
