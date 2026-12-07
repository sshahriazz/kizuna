//! Reactions (7.3) and edits or deletes (7.1) on their way out, with the
//! inbox changes they make: see [`super`] (reads first, pushes last).

use std::sync::Arc;

use super::Here;
use crate::gateway::registry::{At, Push};
use crate::workspaces::{MessageChange, MessageChanged, ReactionChanged, Workspaces};
use kizuna_contract_messaging::{self as messaging, Message as _};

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
    // The author's inbox (13.1), if they are here and can see it now.
    let news = if listeners.contains(&changed.author) {
        author_news(workspaces, changed).await
    } else {
        None
    };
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
    if let Some((push, alert)) = news {
        if let Some(alert) = alert {
            here.alert(changed.author, &alert);
        }
        sessions.push_to(changed.author, uuid::Uuid::nil(), &push);
    }
}

/// What the message's author hears of their inbox: a new notification (its
/// text opened, and its alert if one is due), or one taken away (with the
/// counts now).
async fn author_news(
    workspaces: &Workspaces,
    changed: &ReactionChanged,
) -> Option<(Push, Option<kizuna_contract_readstate::Alert>)> {
    use kizuna_contract_readstate as readstate;
    if let Some(told) = &changed.told {
        match workspaces.inbox_item(told).await {
            Ok(item) => {
                let alert = changed.alert.then(|| crate::workspaces::alert_of(&item, 0));
                let push = Push::new(readstate::NOTIFICATION_CREATED, item.encode_to_vec());
                Some((push, alert))
            }
            Err(e) => {
                tracing::warn!(error = %e, "a reaction's notification couldn't be opened: not told live");
                None
            }
        }
    } else if let Some(id) = changed.untold {
        let updated = readstate::NotificationsUpdated {
            removed_ids: vec![id.as_bytes().to_vec()],
            unread: counts_of(workspaces, changed.author).await,
            ..readstate::NotificationsUpdated::default()
        };
        Some((
            Push::new(readstate::NOTIFICATION_UPDATED, updated.encode_to_vec()),
            None,
        ))
    } else {
        None
    }
}

/// A person's inbox counts now, if readable.
async fn counts_of(
    workspaces: &Workspaces,
    person: uuid::Uuid,
) -> Option<kizuna_contract_readstate::InboxCounts> {
    match workspaces.inbox_counts(person).await {
        Ok(counts) => Some(counts),
        Err(e) => {
            tracing::warn!(error = %e, "inbox counts not readable: told without them");
            None
        }
    }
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
    // A delete: the inbox items it took away, with each person's counts now.
    let mut untold_news = Vec::new();
    if let MessageChange::Deleted { untold, .. } = &changed.change {
        let mut people: Vec<uuid::Uuid> = untold.iter().map(|(p, _)| *p).collect();
        people.sort_unstable();
        people.dedup();
        for person in people.into_iter().filter(|p| listeners.contains(p)) {
            let removed_ids = untold
                .iter()
                .filter(|(p, _)| *p == person)
                .map(|(_, id)| id.as_bytes().to_vec())
                .collect();
            let updated = readstate::NotificationsUpdated {
                removed_ids,
                unread: counts_of(workspaces, person).await,
                ..readstate::NotificationsUpdated::default()
            };
            let push = Push::new(readstate::NOTIFICATION_UPDATED, updated.encode_to_vec());
            untold_news.push((person, push));
        }
    }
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
    if let MessageChange::Deleted { uncounted, .. } = &changed.change {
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
    }
    for (person, push) in untold_news {
        sessions.push_to(person, uuid::Uuid::nil(), &push);
    }
}
