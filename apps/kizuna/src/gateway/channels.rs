//! Live channels (slice 6.1; docs/02 §9.1): which channels a connection
//! hears, and how a new message reaches them.
//!
//! - A connection subscribes to at most `SUBSCRIBE_MAX` channels (the open
//!   conversations and the recently opened), those its person can see
//!   (checked then). Asking again replaces the set; it goes with the
//!   connection ([`super::registry::Sessions::subscribe`]).
//! - A message ([`deliver`]) is checked again on the way out, so whoever
//!   lost `see` since subscribing (banned, a role removed, the channel
//!   made private) stops hearing it: its **listeners** are the people
//!   signed in on this node who may see the channel now
//!   ([`crate::workspaces::Workspaces::listeners`]: members among them, and
//!   for a private channel those whose check says so). Each listener's
//!   subscribed connections get `messaging.message_posted` (the sender's
//!   included: the client keeps one copy per id), and all their
//!   connections `messaging.channel_head_advanced`, for unread. Its cost
//!   follows the people connected here, not the workspace's size.
//! - Best effort, like all realtime fan-out: a connection too far behind
//!   is closed, reconnects and catches up by `seq`.
//!
//! - An edit or a delete (7.1, [`deliver_change`]) goes to the same
//!   subscribed listeners in the channel's order, without a head (it is
//!   never unread); a delete also tells those whose inbox items it took
//!   away, and whose mention counts went down.
//! - The inbox (13.1): whoever a message or a reaction told hears
//!   `readstate.notification_created` on every session, if they can see
//!   the channel now; and `readstate.alert` (13.2) unless they muted it
//!   (decided by the workspaces) or chose do not disturb.
//!
//! One node for now; across nodes each node delivers to its own
//! connections (through NATS later).

use std::sync::Arc;

use super::presence::Presence;
use super::registry::{At, Push, Sessions};
use crate::workspaces::{MessageChange, MessageChanged, Posted, ReactionChanged, Workspaces};
use kizuna_contract_messaging::{self as messaging, Message as _};

/// Who delivers: the connections here, the workspaces, and presence (for
/// do not disturb, 13.2).
#[derive(Clone, Copy)]
pub struct Here<'a> {
    pub sessions: &'a Sessions,
    pub workspaces: &'a Workspaces,
    pub presence: &'a Presence,
}

impl Here<'_> {
    /// Alerts `person` on every session (13.2) unless they chose do not
    /// disturb.
    fn alert(&self, person: uuid::Uuid, alert: &kizuna_contract_readstate::Alert) {
        if self.presence.in_dnd(person) {
            return;
        }
        let push = Push::new(kizuna_contract_readstate::ALERT, alert.encode_to_vec());
        self.sessions.push_to(person, uuid::Uuid::nil(), &push);
    }
}

/// Tells the connections here about a message just committed.
pub async fn deliver(here: Here<'_>, posted: &Posted) {
    let Here {
        sessions,
        workspaces,
        ..
    } = here;
    let listeners = workspaces
        .listeners(posted.workspace, posted.channel, &sessions.principals())
        .await;
    // Where it goes in the channel's order (`Event.scope`, `channel_seq`).
    let at = Some(At {
        workspace: posted.workspace,
        channel: posted.channel,
        seq: posted.message.seq,
    });
    let message = Push {
        at,
        kind: messaging::MESSAGE_POSTED,
        payload: Arc::from(
            messaging::MessagePosted {
                message: Some(posted.message.clone()),
                quoted: posted.quoted.clone(),
            }
            .encode_to_vec(),
        ),
    };
    let head = Push {
        at,
        kind: messaging::CHANNEL_HEAD_ADVANCED,
        payload: Arc::from(posted.head.encode_to_vec()),
    };
    sessions.publish(posted.channel, &listeners, &message, &head);
    // Their mention counts (8.3), on every session, to those who can see
    // it now.
    for (person, state) in &posted.mentioned {
        if listeners.contains(person) {
            let push = Push::new(
                kizuna_contract_readstate::READ_STATE_UPDATED,
                kizuna_contract_readstate::ReadStates {
                    states: vec![state.clone()],
                }
                .encode_to_vec(),
            );
            sessions.push_to(*person, uuid::Uuid::nil(), &push);
        }
    }
    // Their inbox (13.1), on every session, to those who can see it now.
    for (person, told) in &posted.told {
        if listeners.contains(person) {
            let push = Push::new(
                kizuna_contract_readstate::NOTIFICATION_CREATED,
                told.encode_to_vec(),
            );
            sessions.push_to(*person, uuid::Uuid::nil(), &push);
        }
    }
    // OS notifications (13.2), decided per person.
    for (person, alert) in &posted.alerts {
        if listeners.contains(person) {
            here.alert(*person, alert);
        }
    }
}

/// Tells the connections here about a reaction just added or removed
/// (7.3): those subscribed to the channel whose person may see it now
/// (the reactor's own included), in the channel's order. No head goes to
/// the rest: a reaction is never unread.
pub async fn deliver_reaction(here: Here<'_>, changed: &ReactionChanged) {
    let Here {
        sessions,
        workspaces,
        ..
    } = here;
    let listeners = workspaces
        .listeners(changed.workspace, changed.channel, &sessions.principals())
        .await;
    let push = Push {
        at: Some(At {
            workspace: changed.workspace,
            channel: changed.channel,
            seq: changed.seq,
        }),
        kind: if changed.added {
            messaging::reactions::REACTION_ADDED
        } else {
            messaging::reactions::REACTION_REMOVED
        },
        payload: Arc::from(changed.event.encode_to_vec()),
    };
    sessions.publish_to_subscribed(changed.channel, &listeners, &push);
    // The author's inbox (13.1), if they are here and can see it now.
    if listeners.contains(&changed.author) {
        tell_author(here, changed).await;
    }
}

/// The message's author hears their inbox change: a new notification
/// (its text opened), or one taken away (with the counts now).
async fn tell_author(here: Here<'_>, changed: &ReactionChanged) {
    use kizuna_contract_readstate as readstate;
    let Here {
        sessions,
        workspaces,
        ..
    } = here;
    let push = if let Some(told) = &changed.told {
        match workspaces.inbox_item(told).await {
            Ok(item) => {
                if changed.alert {
                    here.alert(changed.author, &crate::workspaces::alert_of(&item, 0));
                }
                Push::new(readstate::NOTIFICATION_CREATED, item.encode_to_vec())
            }
            Err(e) => {
                tracing::warn!(error = %e, "a reaction's notification couldn't be opened: not told live");
                return;
            }
        }
    } else if let Some(id) = changed.untold {
        let unread = match workspaces.inbox_counts(changed.author).await {
            Ok(counts) => Some(counts),
            Err(e) => {
                tracing::warn!(error = %e, "inbox counts not readable: told without them");
                None
            }
        };
        let updated = readstate::NotificationsUpdated {
            removed_ids: vec![id.as_bytes().to_vec()],
            unread,
            ..readstate::NotificationsUpdated::default()
        };
        Push::new(readstate::NOTIFICATION_UPDATED, updated.encode_to_vec())
    } else {
        return;
    };
    sessions.push_to(changed.author, uuid::Uuid::nil(), &push);
}

/// Tells the connections here about an edit or a delete just committed
/// (7.1): those subscribed to the channel whose person may see it now,
/// in the channel's order; a delete's inbox and count changes to those
/// people, on every session.
pub async fn deliver_change(here: Here<'_>, changed: &MessageChanged) {
    use kizuna_contract_readstate as readstate;
    let Here {
        sessions,
        workspaces,
        ..
    } = here;
    let listeners = workspaces
        .listeners(changed.workspace, changed.channel, &sessions.principals())
        .await;
    let (kind, payload) = match &changed.change {
        MessageChange::Edited(event) => (messaging::edits::MESSAGE_EDITED, event.encode_to_vec()),
        MessageChange::Deleted { event, .. } => {
            (messaging::edits::MESSAGE_DELETED, event.encode_to_vec())
        }
    };
    let push = Push {
        at: Some(At {
            workspace: changed.workspace,
            channel: changed.channel,
            seq: changed.seq,
        }),
        kind,
        payload: Arc::from(payload),
    };
    sessions.publish_to_subscribed(changed.channel, &listeners, &push);
    let MessageChange::Deleted {
        untold, uncounted, ..
    } = &changed.change
    else {
        return;
    };
    for (person, state) in uncounted {
        if listeners.contains(person) {
            let push = Push::new(
                readstate::READ_STATE_UPDATED,
                readstate::ReadStates {
                    states: vec![state.clone()],
                }
                .encode_to_vec(),
            );
            sessions.push_to(*person, uuid::Uuid::nil(), &push);
        }
    }
    let mut people: Vec<uuid::Uuid> = untold.iter().map(|(p, _)| *p).collect();
    people.sort_unstable();
    people.dedup();
    for person in people.into_iter().filter(|p| listeners.contains(p)) {
        let removed_ids = untold
            .iter()
            .filter(|(p, _)| *p == person)
            .map(|(_, id)| id.as_bytes().to_vec())
            .collect();
        let unread = match workspaces.inbox_counts(person).await {
            Ok(counts) => Some(counts),
            Err(e) => {
                tracing::warn!(error = %e, "inbox counts not readable: told without them");
                None
            }
        };
        let updated = readstate::NotificationsUpdated {
            removed_ids,
            unread,
            ..readstate::NotificationsUpdated::default()
        };
        let push = Push::new(readstate::NOTIFICATION_UPDATED, updated.encode_to_vec());
        sessions.push_to(person, uuid::Uuid::nil(), &push);
    }
}
