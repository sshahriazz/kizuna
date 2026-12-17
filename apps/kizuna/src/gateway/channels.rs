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
//!   included: the client keeps one copy per id; theirs alone carries the
//!   send's idempotency key, O7, so their app knows its send landed even
//!   when every answer to it was lost), and all their
//!   connections `messaging.channel_head_advanced`, for unread. Its cost
//!   follows the people connected here, not the workspace's size.
//! - A reply in a thread (9.3) goes the same way to the thread's
//!   subscribers, but its head only to the thread's followers, and the
//!   thread's summary (`messaging.thread_updated`) to the channel's
//!   subscribers; its copy in the channel (also sent there) goes as any
//!   message. A thread made goes to the channel's subscribers
//!   (`messaging.thread_started`, in its order).
//! - Best effort, like all realtime fan-out: a connection too far behind
//!   is closed, reconnects and catches up by `seq`.
//!
//! - An edit or a delete (7.1, [`deliver_change`]) goes to the same
//!   subscribed listeners in the channel's order, without a head (it is
//!   never unread); a delete also tells those whose inbox items it took
//!   away, and whose mention counts went down.
//! - A pin or unpin (7.5, [`deliver_pin`]) goes to the same subscribed
//!   listeners; a pin's system message follows as any message.
//! - A message's link cards (11.3, [`deliver_link_cards`]) go to the same
//!   subscribed listeners, in the channel's order.
//! - The inbox (13.1): whoever a message or a reaction told hears
//!   `readstate.notification_created` on every session, if they can see
//!   the channel now; and `readstate.alert` (13.2) unless they muted it,
//!   set it to nothing or are inside their schedule (13.3; decided by the
//!   workspaces) or chose do not disturb; at level all, every message; an
//!   broad `@here` / `@everyone` (13.3), as a mention.
//!
//! One node for now; across nodes each node delivers to its own
//! connections (through NATS later).
//!
//! Every delivery reads first and pushes last, awaiting nothing once its
//! first push is out. A command's own session sends its reply before the
//! events the command caused only if those events are all queued when the
//! command ends (`session.rs`); an await between two pushes lets the loop
//! send the first ones ahead of the reply.

use std::sync::Arc;

#[path = "channels_changes.rs"]
mod changes;

pub use changes::{deliver_change, deliver_reaction};

use super::presence::Presence;
use super::registry::{At, Copies, Push, Sessions};
use crate::workspaces::{CardsChanged, PinUpdate, Posted, ThreadBegun, Workspaces};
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
    pub(crate) fn alert(&self, person: uuid::Uuid, alert: &kizuna_contract_readstate::Alert) {
        if self.presence.in_dnd(person) {
            return;
        }
        let push = Push::new(kizuna_contract_readstate::ALERT, alert.encode_to_vec());
        self.sessions.push_to(person, uuid::Uuid::nil(), &push);
    }
}
/// Tells the connections here about a message just committed, and about
/// its copy in the channel when a thread reply was also sent there (9.3).
pub async fn deliver(here: Here<'_>, posted: &Posted) {
    Delivery::read(here, posted).await.send(here);
}

/// A message's delivery with every read done ([`deliver`]): sending it
/// awaits nothing (see the module docs, last point).
struct Delivery<'p> {
    /// A new forum post's forum (9.5) and who hears of it there.
    forum: Option<(uuid::Uuid, Vec<uuid::Uuid>)>,
    first: Plan<'p>,
    also: Option<Plan<'p>>,
}

impl<'p> Delivery<'p> {
    async fn read(here: Here<'_>, posted: &'p Posted) -> Self {
        let forum = match forum_of(posted) {
            Some(forum) => {
                let listeners = here
                    .workspaces
                    .listeners(posted.workspace, forum, &here.sessions.principals())
                    .await;
                Some((forum, listeners))
            }
            None => None,
        };
        let first = Plan::read(here, posted).await;
        let also = match &posted.also {
            Some(also) => Some(Plan::read(here, also).await),
            None => None,
        };
        Self { forum, first, also }
    }

    fn send(self, here: Here<'_>) {
        // A new forum post (9.5): the forum hears of it first.
        if let (Some((forum, listeners)), Some(created)) = (&self.forum, &self.first.posted.created)
        {
            let push = Push::new(
                kizuna_contract_conversation::forums::THREAD_CREATED,
                created.encode_to_vec(),
            );
            here.sessions
                .publish_to_subscribed(*forum, listeners, &push);
        }
        self.first.send(here);
        if let Some(also) = self.also {
            also.send(here);
        }
    }
}

/// The forum a new forum post (9.5) was made in.
fn forum_of(posted: &Posted) -> Option<uuid::Uuid> {
    let thread = posted.created.as_ref()?.post.as_ref()?.thread.as_ref()?;
    uuid::Uuid::from_slice(&thread.channel_id).ok()
}

/// Tells the channel's subscribers here that a message got a thread
/// (9.3), in the channel's order.
pub async fn deliver_thread_started(here: Here<'_>, begun: &ThreadBegun) {
    let listeners = here
        .workspaces
        .listeners(begun.workspace, begun.channel, &here.sessions.principals())
        .await;
    let push = Push {
        at: Some(At {
            workspace: begun.workspace,
            channel: begun.channel,
            seq: begun.event.seq,
        }),
        kind: messaging::threads::THREAD_STARTED,
        payload: Arc::from(begun.event.encode_to_vec()),
    };
    here.sessions
        .publish_to_subscribed(begun.channel, &listeners, &push);
}

/// One message's delivery to its channel, read first ([`Delivery`]).
struct Plan<'p> {
    posted: &'p Posted,
    /// Who here may see the channel now.
    listeners: Vec<uuid::Uuid>,
    /// A thread reply's (9.3): the thread's followers among them.
    followers: Vec<uuid::Uuid>,
    /// Those alerted of a broad `@here` / `@everyone` (13.3).
    broad: Vec<(uuid::Uuid, kizuna_contract_readstate::Alert)>,
    /// Those alerted of every message, at level all (13.3), but those.
    everything: Vec<(uuid::Uuid, kizuna_contract_readstate::Alert)>,
}

impl<'p> Plan<'p> {
    async fn read(here: Here<'_>, posted: &'p Posted) -> Self {
        let Here {
            sessions,
            workspaces,
            ..
        } = here;
        let listeners = workspaces
            .listeners(posted.workspace, posted.channel, &sessions.principals())
            .await;
        let followers = if posted.thread.is_some() {
            workspaces.followers_among(posted.channel, &listeners).await
        } else {
            Vec::new()
        };
        let broad = workspaces.broad_alerts(posted, &listeners).await;
        let rest: Vec<uuid::Uuid> = listeners
            .iter()
            .filter(|p| !broad.iter().any(|(u, _)| u == *p))
            .copied()
            .collect();
        let everything = workspaces.everything_alerts(posted, &rest).await;
        Self {
            posted,
            listeners,
            followers,
            broad,
            everything,
        }
    }

    fn send(self, here: Here<'_>) {
        let sessions = here.sessions;
        // Where it goes in the channel's order (`Event.scope`, `channel_seq`).
        let at = Some(At {
            workspace: self.posted.workspace,
            channel: self.posted.channel,
            seq: self.posted.message.seq,
        });
        let posted = |key: Option<uuid::Uuid>| {
            let mut message = self.posted.message.clone();
            if let Some(key) = key {
                message.idempotency_key = key.as_bytes().to_vec();
            }
            Push {
                at,
                kind: messaging::MESSAGE_POSTED,
                payload: Arc::from(
                    messaging::MessagePosted {
                        message: Some(message),
                        quoted: self.posted.quoted.clone(),
                    }
                    .encode_to_vec(),
                ),
            }
        };
        let message = posted(None);
        // Its author's copy names the send that wrote it (O7); nobody
        // else's may.
        let author = uuid::Uuid::from_slice(&self.posted.message.author_id).ok();
        let own = author
            .zip(self.posted.key)
            .map(|(author, key)| (author, posted(Some(key))));
        let copies = Copies {
            all: &message,
            own: own.as_ref().map(|(author, push)| (*author, push)),
        };
        let head = Push {
            at,
            kind: messaging::CHANNEL_HEAD_ADVANCED,
            payload: Arc::from(self.posted.head.encode_to_vec()),
        };
        match &self.posted.thread {
            None => sessions.publish(self.posted.channel, &self.listeners, copies, &head),
            // A thread reply (9.3): its message to the thread's subscribers,
            // its head only to its followers (it never makes the channel
            // unread), and the thread's new summary to the channel's
            // subscribers (who may see the thread: the same people).
            Some(summary) => {
                sessions.publish_copies_to_subscribed(self.posted.channel, &self.listeners, copies);
                sessions.publish_head(&self.followers, &head);
                if let Ok(parent) = uuid::Uuid::from_slice(&summary.channel_id) {
                    let updated = messaging::threads::ThreadUpdated {
                        summary: Some(summary.clone()),
                    };
                    let push =
                        Push::new(messaging::threads::THREAD_UPDATED, updated.encode_to_vec());
                    sessions.publish_to_subscribed(parent, &self.listeners, &push);
                }
            }
        }
        // Their mention counts (8.3), on every session, to those who can see
        // it now.
        for (person, state) in &self.posted.mentioned {
            if self.listeners.contains(person) {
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
        for (person, told) in &self.posted.told {
            if self.listeners.contains(person) {
                let push = Push::new(
                    kizuna_contract_readstate::NOTIFICATION_CREATED,
                    told.encode_to_vec(),
                );
                sessions.push_to(*person, uuid::Uuid::nil(), &push);
            }
        }
        // OS notifications (13.2), decided per person; and every message for
        // those here at level all (13.3).
        for (person, alert) in &self.posted.alerts {
            if self.listeners.contains(person) {
                here.alert(*person, alert);
            }
        }
        for (person, alert) in self.broad.iter().chain(&self.everything) {
            here.alert(*person, alert);
        }
    }
}

/// Tells the connections here about a pin or unpin just committed (7.5):
/// the change to those subscribed to the channel whose person may see it
/// now (the pinner's own included), in the channel's order; a pin's
/// "pinned a message" then goes out as any message ([`deliver`]).
pub async fn deliver_pin(here: Here<'_>, update: &PinUpdate) {
    let Here {
        sessions,
        workspaces,
        ..
    } = here;
    let listeners = workspaces
        .listeners(update.workspace, update.channel, &sessions.principals())
        .await;
    let then = match &update.posted {
        Some(posted) => Some(Delivery::read(here, posted).await),
        None => None,
    };
    let push = Push {
        at: Some(At {
            workspace: update.workspace,
            channel: update.channel,
            seq: update.event.seq,
        }),
        kind: if update.pinned {
            messaging::pins::MESSAGE_PINNED
        } else {
            messaging::pins::MESSAGE_UNPINNED
        },
        payload: Arc::from(update.event.encode_to_vec()),
    };
    sessions.publish_to_subscribed(update.channel, &listeners, &push);
    if let Some(then) = then {
        then.send(here);
    }
}

/// Tells the connections here about a message's link cards just stored
/// (11.3): to those subscribed to the channel whose person may see it now.
pub async fn deliver_link_cards(here: Here<'_>, changed: &CardsChanged) {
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
            seq: changed.event.seq,
        }),
        kind: messaging::link_cards::LINK_CARDS_UPDATED,
        payload: Arc::from(changed.event.encode_to_vec()),
    };
    sessions.publish_to_subscribed(changed.channel, &listeners, &push);
}
