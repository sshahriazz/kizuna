//! Messages, pages of history, channel heads and the people who wrote
//! them.

use super::body::Body;
use super::media::MediaFile;
use super::messaging::{LinkCard, ReactionCount, SavedItem, ThreadSummary};
use super::{ChannelId, CustomStatus, IdempotencyKey, MessageId, PersonId, RoleId, WorkspaceId};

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
    /// The originals this page's replies quote that aren't in `messages`
    /// (7.2), each once.
    pub quoted: Vec<ChatMessage>,
    /// The summaries of the threads under this page's messages (9.3), each
    /// once.
    pub threads: Vec<ThreadSummary>,
    /// Which of `messages` you saved for later (7.5), done ones too, each
    /// once: one of them not here isn't saved (G37).
    pub saved: Vec<SavedItem>,
    /// The roots of the threads in `threads` you follow (9.4, G107), each
    /// once: one of them not here isn't followed.
    pub followed: Vec<MessageId>,
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageKind {
    /// Written by a person: its plain text (trimmed, 1 to
    /// [`messages::BODY_MAX`](super::messages::BODY_MAX) characters; the
    /// server writes it from a formatted body) and its render form, built
    /// where it was read (C31).
    Text(Body),
    /// A system message: the author joined the workspace by invite
    /// ("Ada joined #general.").
    Joined,
    /// A system message: the author pinned `message` of the channel (7.5;
    /// it may have been unpinned or deleted since).
    Pinned { message: MessageId },
    /// Its key was destroyed, so nobody can read it any more (slice 6.2):
    /// shown as a muted "This message can't be shown."
    Unreadable,
    /// Deleted (7.1): a tombstone in its place, its author, time and the
    /// message it replied to kept, without words, mentions, reactions or
    /// files.
    Deleted,
}

/// Whom a message mentions (7.4), as the server kept them from its words:
/// only these ping.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mentions {
    pub people: Vec<PersonId>,
    pub roles: Vec<RoleId>,
    /// @channel or @everyone.
    pub everyone: bool,
    /// @here.
    pub here: bool,
}

/// A message in a channel (the catalog's `Message`).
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
    /// The message of the same channel it replies to (7.2).
    pub reply_to: Option<MessageId>,
    /// Whom it mentions (7.4).
    pub mentions: Mentions,
    /// Its reactions, in the order they first came (7.3).
    pub reactions: Vec<ReactionCount>,
    /// When its words were last edited (7.1): "(edited)".
    pub edited_at_ms: Option<i64>,
    /// The thread under it (9.3); its summary is the store's.
    pub thread: Option<ChannelId>,
    /// A thread reply also sent to the channel: the thread it came from.
    pub from_thread: Option<ChannelId>,
    /// Pinned in its channel (7.5).
    pub pinned: bool,
    /// Cards for its first links (11.3).
    pub link_cards: Vec<LinkCard>,
    /// The files sent with it (11.1, the wire's `Message.attachments`), in
    /// the order they were attached: each [`FileState::Ready`] in the
    /// message's channel, with its preview (11.2) if its sender's app made
    /// one. One whose name can't be opened just now has an empty
    /// `filename`.
    ///
    /// [`FileState::Ready`]: super::media::FileState::Ready
    pub attachments: Vec<MediaFile>,
    /// The idempotency key of your send that wrote it, on your own copies
    /// only (pushed, and in pages and resyncs, while the server keeps the
    /// key): the outbox knows its send landed by it (O7). `None` on
    /// everyone else's, and on yours once the key is gone.
    pub send_key: Option<IdempotencyKey>,
}

impl ChatMessage {
    /// Message `id` at `seq` of `channel_id` by `author_id`, saying `kind`
    /// at `created_at_ms`: not a reply, mentioning nobody, with no
    /// reactions, thread, pin, link cards, files or send key, never edited.
    #[must_use]
    pub fn new(
        channel_id: ChannelId,
        id: MessageId,
        seq: u64,
        author_id: PersonId,
        kind: MessageKind,
        created_at_ms: i64,
    ) -> Self {
        Self {
            channel_id,
            id,
            seq,
            author_id,
            kind,
            created_at_ms,
            reply_to: None,
            mentions: Mentions::default(),
            reactions: Vec::new(),
            edited_at_ms: None,
            thread: None,
            from_thread: None,
            pinned: false,
            link_cards: Vec::new(),
            attachments: Vec::new(),
            send_key: None,
        }
    }

    /// The people whose names the message shows: its author and the people it mentions
    /// (their profiles are wanted to draw it).
    pub fn people(&self) -> impl Iterator<Item = PersonId> + '_ {
        std::iter::once(self.author_id).chain(self.mentions.people.iter().copied())
    }

    /// The text a person wrote (`None`: a system message, or one deleted
    /// or that can't be read).
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.body().map(Body::text)
    }

    /// What a person wrote, with its render form (`None` as for
    /// [`ChatMessage::text`]).
    #[must_use]
    pub fn body(&self) -> Option<&Body> {
        match &self.kind {
            MessageKind::Text(body) => Some(body),
            MessageKind::Joined
            | MessageKind::Pinned { .. }
            | MessageKind::Unreadable
            | MessageKind::Deleted => None,
        }
    }

    /// Emptied to a tombstone (7.1): its words, mentions, reactions, pin,
    /// cards and files gone; its place, author, time and reply kept.
    pub fn delete(&mut self) {
        self.kind = MessageKind::Deleted;
        self.mentions = Mentions::default();
        self.reactions.clear();
        self.pinned = false;
        self.link_cards.clear();
        self.attachments.clear();
    }

    /// `emoji`'s count on it is `count` now (0: gone), and whether the
    /// person is one of them when `me` says; a new emoji goes last.
    pub fn set_reaction(&mut self, emoji: &str, count: u32, me: Option<bool>) {
        match self.reactions.iter().position(|r| r.emoji == emoji) {
            Some(at) if count == 0 => {
                self.reactions.remove(at);
            }
            Some(at) => {
                if let Some(r) = self.reactions.get_mut(at) {
                    r.count = count;
                    if let Some(me) = me {
                        r.me = me;
                    }
                }
            }
            None if count > 0 => self.reactions.push(ReactionCount {
                emoji: emoji.to_owned(),
                count,
                me: me.unwrap_or(false),
            }),
            None => {}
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
    /// Messages pinned in it (7.5): the header shows it when above 0.
    pub pin_count: u32,
}

/// A person as others see them (the catalog's `Profile`): 6.1's names,
/// and what they say of themselves (3.4), their status (8.4) and their
/// picture (11.5, C24).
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
    /// Their uploaded picture (the catalog's `Profile.avatar_asset_id`),
    /// read like a file (`media.authorize_downloads`); `None`: their
    /// initials on [`Profile::picture_colour`].
    pub avatar: Option<super::AttachmentId>,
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
            avatar: None,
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

    #[test]
    fn reactions_count_and_a_delete_leaves_a_tombstone() {
        let mut m = ChatMessage::new(
            Id::from_u128(1),
            Id::from_u128(2),
            7,
            Id::from_u128(3),
            MessageKind::Text("hi".into()),
            1_700,
        );
        m.set_reaction("👍", 1, Some(true));
        m.set_reaction("🎉", 2, None);
        m.set_reaction("👍", 2, None);
        assert_eq!(
            m.reactions,
            [
                ReactionCount {
                    emoji: "👍".into(),
                    count: 2,
                    me: true
                },
                ReactionCount {
                    emoji: "🎉".into(),
                    count: 2,
                    me: false
                },
            ],
            "first come first; me kept when not said"
        );
        m.set_reaction("👍", 0, Some(false));
        m.set_reaction("🙂", 0, None);
        assert_eq!(m.reactions.len(), 1, "0 takes it off; nothing new at 0");
        m.pinned = true;
        m.reply_to = Some(Id::from_u128(9));
        m.attachments.push(crate::backend::media::MediaFile {
            id: Id::from_u128(10),
            channel: Some(m.channel_id),
            state: crate::backend::media::FileState::Ready,
            filename: "cat.png".into(),
            content_type: "image/png".into(),
            size_bytes: 1,
            width: 1,
            height: 1,
            duration_ms: 0,
            blurhash: String::new(),
            preview: None,
            preview_of: None,
            picture: None,
        });
        m.delete();
        assert_eq!(m.kind, MessageKind::Deleted);
        assert_eq!(m.text(), None);
        assert!(m.reactions.is_empty() && !m.pinned);
        assert!(m.attachments.is_empty(), "its files go with its words");
        assert_eq!(m.reply_to, Some(Id::from_u128(9)), "the reply is kept");
    }
}
