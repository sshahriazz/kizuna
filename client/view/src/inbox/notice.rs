//! What an OS notification says for an alert (docs/04 §9.11 "OS
//! notification: drawn by the OS"; the sample's `os.rs`): a title naming
//! who and where ("Mei Chen in #design"; in a DM only who), their words
//! (a reaction: "Reacted 🎉 to “Ship it”"), the buttons, and what Mark as
//! read and opening it need. A summary (what do not disturb held) says
//! how many of each.
//!
//! The host posts it through the OS (never the engine) after
//! `Engine::should_notify` said yes, and keeps it by its tag to answer the
//! OS's response.
//!
//! - **Topics:** those of [`super::place`] for the alert's workspace.

use kizuna_client_core::backend::{
    Alert, AlertKind, AlertSummary, ChannelId, MessageId, NotificationId, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::place::{Target, place, topics as place_topics};
use super::words;
use crate::channel::words::UNREADABLE;

/// An OS notification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Notice {
    /// Its identity at the OS: the same alert again replaces it.
    pub tag: String,
    pub title: String,
    pub body: String,
    /// What opening it shows (`None`: a summary, which opens the inbox).
    pub target: Option<Target>,
    /// The inbox's notification it is about (Mark as read).
    pub notification: Option<NotificationId>,
    /// The conversation and the message's seq (Mark as read reads up to
    /// it; 0 for a reaction).
    pub read_to: Option<(ChannelId, u64)>,
    pub message: Option<MessageId>,
    /// Its buttons: Mark as read where there is something to mark, Reply
    /// where there is a conversation to answer in.
    pub mark_read: bool,
    pub reply: bool,
}

/// The topics [`notice`] reads for an alert in `workspace`.
pub fn topics(workspace: Option<WorkspaceId>) -> Vec<Topic> {
    place_topics(workspace).collect()
}

/// The notice for `alert`, with the names known now.
#[must_use]
pub fn notice(engine: &Engine, alert: &Alert) -> Notice {
    let channel = match (alert.kind, alert.channel) {
        (AlertKind::Summary, _) | (_, None) => return summary(alert),
        (_, Some(channel)) => channel,
    };
    let who = alert
        .actor
        .map_or_else(String::new, |a| engine.people().name(a));
    let at = place(engine, alert.workspace, channel);
    let title = match (at.target, at.shown.is_empty(), who.is_empty()) {
        (Target::Dm { .. }, ..) | (_, true, _) => who,
        (_, false, true) => at.shown.clone(),
        // "Aiko in a thread in #design", as it is said.
        (Target::Thread { .. }, false, false) => format!("{who} {}", at.spoken),
        (_, false, false) => format!("{who} in {}", at.shown),
    };
    let text = if alert.unreadable || alert.text.is_empty() {
        UNREADABLE.to_owned()
    } else {
        alert.text.clone()
    };
    let body = match alert.kind {
        AlertKind::Reaction if !alert.unreadable => reacted(&alert.emoji, &text),
        _ => text,
    };
    let tag = alert.notification.map_or_else(
        || format!("kizuna-{channel}-{}", alert.seq),
        |n| format!("kizuna-{n}"),
    );
    let read_to = (alert.seq > 0).then_some((channel, alert.seq));
    Notice {
        tag,
        title,
        body,
        target: Some(at.target),
        notification: alert.notification,
        read_to,
        message: alert.message,
        mark_read: alert.notification.is_some() || read_to.is_some(),
        reply: true,
    }
}

/// "Reacted 🎉 to “Ship it”".
fn reacted(emoji: &str, text: &str) -> String {
    if emoji.is_empty() {
        format!("Reacted to “{text}”")
    } else {
        format!("Reacted {emoji} to “{text}”")
    }
}

/// What do not disturb held: "3 mentions, 1 reaction and 2 direct
/// messages while you were away".
fn summary(alert: &Alert) -> Notice {
    let s = alert.summary.unwrap_or_default();
    Notice {
        tag: format!("kizuna-summary-{}", s.to_ms),
        title: words::SUMMARY_TITLE.to_owned(),
        body: held(&s),
        target: None,
        notification: None,
        read_to: None,
        message: None,
        mark_read: false,
        reply: false,
    }
}

/// The counts in words: "3 mentions, 1 reaction and 2 direct messages".
#[must_use]
pub fn held(s: &AlertSummary) -> String {
    let count = |n: u32, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let parts: Vec<String> = [
        count(s.mentions, "mention", "mentions"),
        count(s.reactions, "reaction", "reactions"),
        count(s.direct_messages, "direct message", "direct messages"),
    ]
    .into_iter()
    .flatten()
    .collect();
    match parts.as_slice() {
        [] => words::NOTHING_NEW.to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
