//! The inbox (slice 13.1) and alerts (13.2) on the wire.

use kizuna_client_core::backend::{
    Alert, AlertKind, AlertSummary, IdError, InboxCounts, Notification, NotificationKind,
    NotificationTarget, NotificationsPage, NotificationsQuery, NotificationsUpdated,
    ReadStateReply,
};
use kizuna_contract_envelope::Any;
use kizuna_contract_readstate as readstate;

use super::super::ids::{all, id, ids, maybe_id, optional_id, to_wire};
use super::super::{Fault, Request, decode};

/// The wire's kind; every kind for none.
fn kind_to_wire(kind: Option<NotificationKind>) -> readstate::NotificationKind {
    match kind {
        None => readstate::NotificationKind::Unspecified,
        Some(NotificationKind::Mention) => readstate::NotificationKind::Mention,
        Some(NotificationKind::Reply) => readstate::NotificationKind::Reply,
        Some(NotificationKind::Reaction) => readstate::NotificationKind::Reaction,
    }
}

/// `readstate.fetch_notifications`.
pub(super) fn fetch(query: &NotificationsQuery) -> Request {
    Request::new(
        readstate::FETCH_NOTIFICATIONS,
        &readstate::FetchNotifications {
            kind: kind_to_wire(query.kind).into(),
            before_id: optional_id(query.before),
            limit: query.limit,
        },
    )
}

/// `readstate.set_notifications_read`: the one target the app chose.
pub(super) fn set_read(target: &NotificationTarget, read: bool) -> Request {
    let mut asked = readstate::SetNotificationsRead {
        read,
        ..readstate::SetNotificationsRead::default()
    };
    match target {
        NotificationTarget::Ids(list) => asked.ids = to_wire(list),
        NotificationTarget::All => asked.all = true,
        NotificationTarget::Channel(c) => asked.channel_id = c.to_wire(),
    }
    Request::new(readstate::SET_NOTIFICATIONS_READ, &asked)
}

/// A page of the inbox.
pub(super) fn page(any: &Any) -> Result<ReadStateReply, Fault> {
    let got: readstate::Notifications = decode(any, readstate::NOTIFICATIONS_TYPE)?;
    Ok(ReadStateReply::Notifications(NotificationsPage {
        notifications: all(got.notifications, notification)?
            .into_iter()
            .flatten()
            .collect(),
        more: got.more,
        unread: got.unread.map(counts).unwrap_or_default(),
    }))
}

/// Notifications marked or taken away, as answered.
pub(super) fn updated(any: &Any) -> Result<ReadStateReply, Fault> {
    let got: readstate::NotificationsUpdated = decode(any, readstate::NOTIFICATIONS_UPDATED_TYPE)?;
    Ok(ReadStateReply::NotificationsUpdated(changed(got)?))
}

/// Notifications marked or taken away, as the app keeps it.
pub(super) fn changed(u: readstate::NotificationsUpdated) -> Result<NotificationsUpdated, IdError> {
    Ok(NotificationsUpdated {
        ids: ids(&u.ids)?,
        all: u.all,
        channel: maybe_id(&u.channel_id)?,
        read: u.read,
        removed: ids(&u.removed_ids)?,
        unread: u.unread.map(counts),
    })
}

fn counts(c: readstate::InboxCounts) -> InboxCounts {
    InboxCounts {
        all: c.all,
        mentions: c.mentions,
        replies: c.replies,
        reactions: c.reactions,
    }
}

/// A notification as the app keeps it; `None` for a kind this build
/// doesn't know (a newer server's). A bad id is an error.
pub(super) fn notification(n: readstate::Notification) -> Result<Option<Notification>, IdError> {
    let kind = match n.kind() {
        readstate::NotificationKind::Mention => NotificationKind::Mention,
        readstate::NotificationKind::Reply => NotificationKind::Reply,
        readstate::NotificationKind::Reaction => NotificationKind::Reaction,
        readstate::NotificationKind::Unspecified => return Ok(None),
    };
    Ok(Some(Notification {
        id: id(&n.id)?,
        kind,
        workspace: maybe_id(&n.workspace_id)?,
        channel: id(&n.channel_id)?,
        message: id(&n.message_id)?,
        actor: id(&n.actor_id)?,
        emoji: n.emoji,
        created_at_ms: n.created_at_ms,
        read: n.read,
        text: n.text,
        unreadable: n.unreadable,
    }))
}

/// An alert as the app keeps it; `None` for a kind this build doesn't
/// know. A bad id is an error.
pub(super) fn alert(a: readstate::Alert) -> Result<Option<Alert>, IdError> {
    let kind = match a.kind() {
        readstate::AlertKind::Mention => AlertKind::Mention,
        readstate::AlertKind::Reply => AlertKind::Reply,
        readstate::AlertKind::Reaction => AlertKind::Reaction,
        readstate::AlertKind::DirectMessage => AlertKind::DirectMessage,
        readstate::AlertKind::Message => AlertKind::Message,
        readstate::AlertKind::Summary => AlertKind::Summary,
        readstate::AlertKind::Unspecified => return Ok(None),
    };
    Ok(Some(Alert {
        kind,
        workspace: maybe_id(&a.workspace_id)?,
        channel: maybe_id(&a.channel_id)?,
        message: maybe_id(&a.message_id)?,
        seq: a.seq,
        actor: maybe_id(&a.actor_id)?,
        emoji: a.emoji,
        text: a.text,
        unreadable: a.unreadable,
        notification: maybe_id(&a.notification_id)?,
        created_at_ms: a.created_at_ms,
        summary: a.summary.map(|s| AlertSummary {
            mentions: s.mentions,
            reactions: s.reactions,
            direct_messages: s.direct_messages,
            from_ms: s.from_ms,
            to_ms: s.to_ms,
        }),
        urgent: a.urgent,
    }))
}
