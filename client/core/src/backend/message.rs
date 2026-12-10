//! Messages, pages of history, channel heads and the people who wrote
//! them.

use super::{ChannelId, CustomStatus, MessageId, PersonId, WorkspaceId};

/// A page of a channel's messages
/// ([`MessagingReply::History`](super::MessagingReply::History)).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct History {
    /// Oldest first.
    pub messages: Vec<ChatMessage>,
    /// Older messages exist before the first one here.
    pub more_before: bool,
    /// Newer messages exist after the last one here.
    pub more_after: bool,
    /// The channel's head when the page was read (0: no messages yet).
    pub last_seq: u64,
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageKind {
    /// Written by a person: plain text in 6.1 (trimmed, 1 to
    /// [`messages::BODY_MAX`](super::messages::BODY_MAX) characters).
    Text(String),
    /// A system message: the author joined the workspace by invite
    /// ("Ada joined #general.").
    Joined,
    /// Its key was destroyed, so nobody can read it any more (slice 6.2):
    /// shown as a muted "This message can't be shown."
    Unreadable,
}

/// A message in a channel (the catalog's `Message`; 6.1's fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub channel_id: ChannelId,
    /// A UUIDv7: an address, not the order.
    pub id: MessageId,
    /// Its place in the channel: the order (ADR 031).
    pub seq: u64,
    /// Who wrote it; for a system message, whom it is about.
    pub author_id: PersonId,
    pub kind: MessageKind,
    /// Unix milliseconds.
    pub created_at_ms: i64,
}

impl ChatMessage {
    /// The text a person wrote (`None`: a system message).
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            MessageKind::Text(t) => Some(t),
            MessageKind::Joined | MessageKind::Unreadable => None,
        }
    }
}

/// Where a channel is (the catalog's `ChannelHead`, without the body):
/// what unread compares against (8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelHead {
    /// `None` for a DM or group DM (they belong to no workspace).
    pub workspace_id: Option<WorkspaceId>,
    pub channel_id: ChannelId,
    /// Every channel event (later: edits, deletes, reactions).
    pub last_seq: u64,
    /// New messages only.
    pub last_message_seq: u64,
    /// `None` before the first message.
    pub last_message_id: Option<MessageId>,
    /// Unix milliseconds.
    pub last_message_at_ms: i64,
}

/// A person as others see them (the catalog's `Profile`): 6.1's names,
/// and what they say of themselves (3.4) and their status (8.4). Their
/// picture is C24's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: PersonId,
    /// Fixed once chosen; empty until the person picks one.
    pub username: String,
    /// May be empty.
    pub display_name: String,
    /// Empty: not given.
    pub pronouns: String,
    /// What they do; empty: not given.
    pub title: String,
    /// An IANA time zone ("Asia/Taipei"); empty: not given.
    pub timezone: String,
    /// Their picture's colour, 0 to 15 of the palette; `None`: the app
    /// picks one from the id.
    pub picture_colour: Option<u32>,
    /// Their custom status; `None` when none, or once it expired at the
    /// server.
    pub status: Option<CustomStatus>,
}

/// What a message's author is called when nothing is known about them.
pub const SOMEONE: &str = "Someone";

impl Profile {
    /// Person `id` called `username` and `display_name`, saying nothing
    /// more of themselves.
    #[must_use]
    pub fn new(id: PersonId, username: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            id,
            username: username.into(),
            display_name: display_name.into(),
            pronouns: String::new(),
            title: String::new(),
            timezone: String::new(),
            picture_colour: None,
            status: None,
        }
    }

    /// What people see them called: their display name, else @username,
    /// else [`SOMEONE`].
    #[must_use]
    pub fn name(&self) -> String {
        let display = self.display_name.trim();
        if !display.is_empty() {
            display.to_owned()
        } else if self.username.is_empty() {
            SOMEONE.to_owned()
        } else {
            format!("@{}", self.username)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Id;

    #[test]
    fn people_are_called_by_their_display_name_then_username() {
        let p = |username: &str, display_name: &str| {
            Profile::new(Id::from_bytes([9u8; 16]), username, display_name)
        };
        assert_eq!(p("ada", "Ada Okafor").name(), "Ada Okafor");
        assert_eq!(p("ada", "  ").name(), "@ada");
        assert_eq!(p("", "").name(), SOMEONE);
    }
}
