//! Alerts (slice 13.2; docs/02 §9.12): who should get an OS notification,
//! decided per person by the server; each device then skips the
//! conversation it has open and focused, or all of them when its desktop
//! notifications are off.
//!
//! - **For whom:** whoever the inbox told (a direct mention, a reply to
//!   their message, a reaction to it: [`super::inbox`]) and, in a DM,
//!   everyone but the author for every message. Never the author.
//! - **Every message** (13.3) in a workspace channel, for those at level
//!   all ([`Workspaces::everything_alerts`]), decided at delivery among the
//!   people connected who may see it: not its author, system messages nor
//!   thread replies.
//! - **Unless** they muted the channel, its workspace or everything, their
//!   level there is nothing, or their do not disturb schedule is on (one
//!   read for all of a message's candidates: readstate's
//!   [`kizuna_module_readstate::Hush`]), here; can't see the channel now,
//!   or chose do not disturb, at delivery (the gateway knows who is
//!   connected and their presence).
//! - **Broad mentions** (13.3): an `@here` / `@everyone` its author may
//!   send alerts everyone it reaches at level mentions, as a mention
//!   ([`Workspaces::broad_alerts`], decided at delivery among the people
//!   connected who may see it), with the usual mute, level and schedule.
//! - **Urgent mentions** (13.3): a message in a DM or group DM, and a
//!   broad mention from someone who may manage the workspace. They pass
//!   the schedule of those whose urgent bypass is on (marked `urgent`),
//!   never a mute, level nothing or a do not disturb chosen in presence.
//!   Nothing else passes.

use std::collections::HashMap;

use kizuna_contract_messaging::MessageKind;
use kizuna_contract_readstate::{self as contract, AlertKind, NotificationKind};
use kizuna_module_readstate::{Hush, Level};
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
        ..contract::Alert::default()
    }
}

impl Workspaces {
    /// How each of `people` takes an alert in `channel` (in `workspace`)
    /// now: level, mute, schedule. A failed read alerts nobody (logged):
    /// better silent than noisy in a muted channel.
    pub(super) async fn hush(
        &self,
        people: &[Uuid],
        (channel, workspace): (Uuid, Option<Uuid>),
    ) -> Option<HashMap<Uuid, Hush>> {
        match self.readstate.hush_among(people, channel, workspace).await {
            Ok(hush) => Some(hush),
            Err(e) => {
                tracing::warn!(error = %e, %channel, "preferences not readable: nobody alerted");
                None
            }
        }
    }

    /// Whether `person` takes an alert about them (a mention, reply,
    /// reaction or DM) in `place` now.
    pub(super) async fn lets_about(&self, person: Uuid, place: (Uuid, Option<Uuid>)) -> bool {
        self.hush(&[person], place)
            .await
            .is_some_and(|h| lets(&h, person, Level::Mentions))
    }

    /// The alerts for every message (13.3): `posted`, a new message in a
    /// workspace channel (not a system message nor a thread reply), to
    /// those of `listeners` (connected, may see it) at level all there,
    /// not muted nor in their schedule; never its author nor anyone it
    /// already alerts or told.
    pub async fn everything_alerts(
        &self,
        posted: &Posted,
        listeners: &[Uuid],
    ) -> Vec<(Uuid, contract::Alert)> {
        let m = &posted.message;
        if posted.workspace.is_none() || posted.thread.is_some() || m.kind() == MessageKind::System
        {
            return Vec::new();
        }
        let author = Uuid::from_slice(&m.author_id).ok();
        let people: Vec<Uuid> = listeners
            .iter()
            .filter(|p| Some(**p) != author)
            .filter(|p| !posted.alerts.iter().any(|(a, _)| a == *p))
            .filter(|p| !posted.told.iter().any(|(t, _)| t == *p))
            .copied()
            .collect();
        if people.is_empty() {
            return Vec::new();
        }
        let Some(hush) = self.hush(&people, (posted.channel, posted.workspace)).await else {
            return Vec::new();
        };
        let alert = contract::Alert {
            kind: AlertKind::Message.into(),
            workspace_id: posted
                .workspace
                .map(|w| w.as_bytes().to_vec())
                .unwrap_or_default(),
            channel_id: m.channel_id.clone(),
            message_id: m.id.clone(),
            seq: m.seq,
            actor_id: m.author_id.clone(),
            text: m.body.as_ref().map(|b| b.text.clone()).unwrap_or_default(),
            created_at_ms: m.created_at_ms,
            ..contract::Alert::default()
        };
        people
            .into_iter()
            .filter(|p| {
                hush.get(p)
                    .is_some_and(|h| h.level == Level::All && h.lets(Level::All))
            })
            .map(|p| (p, alert.clone()))
            .collect()
    }

    /// The alerts `posted` raises: those it told in the inbox, and in a DM
    /// the `others` (participants but its author); without those who
    /// muted the channel, set it to nothing or are in their schedule.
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
        let Some(hush) = self.hush(&people, (posted.channel, posted.workspace)).await else {
            return Vec::new();
        };
        if posted.workspace.is_some() {
            alerts.retain(|(p, _)| lets(&hush, *p, Level::Mentions));
            return alerts;
        }
        // A DM or group DM: urgent (13.3).
        alerts
            .into_iter()
            .filter_map(|(p, mut alert)| {
                let h = hush.get(&p).copied().unwrap_or(Hush::DEFAULT);
                alert.urgent = h.breaks_through();
                h.lets_urgent(Level::Mentions).then_some((p, alert))
            })
            .collect()
    }

    /// The alerts of a broad `@here` / `@everyone` (13.3, `posted.broad`)
    /// to those of `listeners` (connected, may see it) it doesn't already
    /// alert or tell, never its author: as a mention at level mentions;
    /// an urgent one (`posted.urgent`) also through their schedule when
    /// their urgent bypass is on.
    pub async fn broad_alerts(
        &self,
        posted: &Posted,
        listeners: &[Uuid],
    ) -> Vec<(Uuid, contract::Alert)> {
        if !posted.broad {
            return Vec::new();
        }
        let m = &posted.message;
        let author = Uuid::from_slice(&m.author_id).ok();
        let people: Vec<Uuid> = listeners
            .iter()
            .filter(|p| Some(**p) != author)
            .filter(|p| !posted.alerts.iter().any(|(a, _)| a == *p))
            .filter(|p| !posted.told.iter().any(|(t, _)| t == *p))
            .copied()
            .collect();
        if people.is_empty() {
            return Vec::new();
        }
        let Some(hush) = self.hush(&people, (posted.channel, posted.workspace)).await else {
            return Vec::new();
        };
        let alert = contract::Alert {
            kind: AlertKind::Mention.into(),
            workspace_id: posted
                .workspace
                .map(|w| w.as_bytes().to_vec())
                .unwrap_or_default(),
            channel_id: m.channel_id.clone(),
            message_id: m.id.clone(),
            seq: m.seq,
            actor_id: m.author_id.clone(),
            text: m.body.as_ref().map(|b| b.text.clone()).unwrap_or_default(),
            created_at_ms: m.created_at_ms,
            ..contract::Alert::default()
        };
        people
            .into_iter()
            .filter_map(|p| {
                let h = hush.get(&p).copied().unwrap_or(Hush::DEFAULT);
                let mut alert = alert.clone();
                if posted.urgent {
                    alert.urgent = h.breaks_through();
                    h.lets_urgent(Level::Mentions).then_some((p, alert))
                } else {
                    h.lets(Level::Mentions).then_some((p, alert))
                }
            })
            .collect()
    }
}

/// Whether `person` takes an alert at `wanted` (nothing set: the default).
fn lets(hush: &HashMap<Uuid, Hush>, person: Uuid, wanted: Level) -> bool {
    hush.get(&person)
        .copied()
        .unwrap_or(Hush::DEFAULT)
        .lets(wanted)
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "urgent_tests.rs"]
mod urgent_tests;
