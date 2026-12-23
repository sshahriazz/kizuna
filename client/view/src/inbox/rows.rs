//! One notification as an inbox row: who did what where on the label line
//! ("Mei Chen mentioned you in #design"), their words under it (a
//! reaction: the emoji and your message, quoted), how long ago at the end,
//! and what a screen reader hears ("Mei Chen mentioned you in #design: …,
//! 4 minutes ago, unread"), the sample's.

use kizuna_client_core::backend::{Notification, NotificationId, NotificationKind};
use kizuna_client_engine::Engine;

use super::opening::Destination;
use super::place::place;
use super::{InboxArgs, words};
use crate::channel::words::UNREADABLE;

/// One row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InboxRow {
    pub id: NotificationId,
    pub kind: NotificationKind,
    pub unread: bool,
    /// "Mei Chen mentioned you in #design".
    pub label: String,
    /// Their words, or for a reaction the emoji and your message ("🎉
    /// “Ship it”"); [`UNREADABLE`] when it can't be shown.
    pub detail: String,
    /// "4 min ago", and in full for screen readers ("4 minutes ago").
    pub time: String,
    pub time_full: String,
    /// What a screen reader hears for the row.
    pub a11y_label: String,
    /// What opening it shows.
    pub to: Destination,
}

/// The row for `n`.
pub(super) fn row(engine: &Engine, n: &Notification, args: &InboxArgs) -> InboxRow {
    let who = engine.people().name(n.actor);
    let verb = match n.kind {
        NotificationKind::Mention => words::MENTIONED.to_owned(),
        NotificationKind::Reply => words::REPLIED.to_owned(),
        NotificationKind::Reaction => words::reacted(&n.emoji),
    };
    let at = place(engine, n.workspace, n.channel);
    let label = if at.shown.is_empty() {
        format!("{who} {verb}")
    } else {
        format!("{who} {verb} {}", at.spoken)
    };
    let text = if n.unreadable || n.text.is_empty() {
        UNREADABLE.to_owned()
    } else {
        n.text.clone()
    };
    let detail = match n.kind {
        NotificationKind::Reaction if !n.unreadable => format!("“{text}”"),
        _ => text,
    };
    let (time, time_full) = args.calendar.ago(n.created_at_ms, args.now.unix_ms());
    let mut a11y_label = format!("{label}: {detail}, {time_full}");
    if !n.read {
        a11y_label.push_str(", unread");
    }
    InboxRow {
        id: n.id,
        kind: n.kind,
        unread: !n.read,
        label,
        detail,
        time,
        time_full,
        a11y_label,
        to: Destination {
            workspace: n.workspace,
            conversation: n.channel,
            message: Some(n.message),
        },
    }
}
