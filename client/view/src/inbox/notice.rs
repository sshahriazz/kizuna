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

use std::time::Duration;

use kizuna_client_core::backend::{
    Alert, AlertKind, AlertSummary, ChannelId, NotificationId, PersonId, Profile, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::opening::Destination;
use super::place::{Target, place, topics as place_topics};
use super::tag::Tag;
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
    pub to: Option<Destination>,
    /// The inbox's notification it is about (Mark as read).
    pub notification: Option<NotificationId>,
    /// The conversation and the message's seq (Mark as read reads up to
    /// it; 0 for a reaction).
    pub read_to: Option<(ChannelId, u64)>,
    /// Whom it is from, for their picture in the app's own notification.
    pub from: Option<PersonId>,
    /// Its buttons: Mark as read where there is something to mark, Reply
    /// where there is a conversation to answer in.
    pub mark_read: bool,
    pub reply: bool,
}

/// The topics [`notice`] reads for an alert in `workspace`.
pub fn topics(workspace: Option<WorkspaceId>) -> Vec<Topic> {
    place_topics(workspace).collect()
}

/// How long after the last key, click, scroll or move of the pointer in the
/// window someone is taken to be at it, so an alert shows in the app and
/// not through the OS (G155).
pub const IN_USE_FOR: Duration = Duration::from_secs(60);

/// How long an alert waits for the name of whom it is from ([`awaits_name`]).
pub const PATIENCE: Duration = Duration::from_secs(4);

/// Whether whom `alert` is from is still being asked for: the host holds
/// it for the answer (one request for everyone it waits on), so it is
/// titled with their name.
#[must_use]
pub fn awaits_name(engine: &Engine, alert: &Alert) -> bool {
    let people = engine.people();
    alert
        .actor
        .is_some_and(|a| people.get(a).is_none() && people.pending(a))
}

/// The notice for `alert`, with the names known now.
#[must_use]
pub fn notice(engine: &Engine, alert: &Alert) -> Notice {
    let channel = match (alert.kind, alert.channel) {
        (AlertKind::Summary, _) | (_, None) => return summary(alert),
        (_, Some(channel)) => channel,
    };
    // Never "Someone": with no name to be had the title says where.
    let who = alert
        .actor
        .and_then(|a| engine.people().get(a))
        .map_or_else(String::new, Profile::name);
    let at = place(engine, alert.workspace, channel);
    let title = match (at.target, at.shown.is_empty(), who.is_empty()) {
        (_, true, true) => words::NEW_MESSAGE.to_owned(),
        (Target::Dm { .. }, false, true) => at.shown,
        (Target::Dm { .. }, ..) | (_, true, _) => who,
        (_, false, true) => at.shown,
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
    let tag = Tag::of(alert, channel, engine.me());
    let read_to = (alert.seq > 0).then_some((channel, alert.seq));
    Notice {
        tag: tag.to_string(),
        title,
        body,
        to: Some(tag.to),
        notification: alert.notification,
        read_to,
        from: alert.actor,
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
        to: None,
        notification: None,
        read_to: None,
        from: None,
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
