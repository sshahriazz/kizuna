//! What you may do with one message (docs/04 §9.6 "Hover toolbar", §9.9 its More menu, §11.2
//! its keys), worked out when asked (the menu opening, a key pressed), not for every row; and
//! the words those places use.
//!
//! - **Reply** where you may post; **Reply in thread** outside a thread (threads don't nest),
//!   opening the thread under it or starting one; **Edit** your own; **Delete** your own, or
//!   anyone's where you manage messages; **Pin or Unpin** where you may pin; **Save** or
//!   **Remove from saved**; **Copy text**; **View profile**; adding a reaction as the row's
//!   [`AddReaction`] says.
//! - Copy link, Mark unread and Forward (owner decision D5) need server parts that don't exist
//!   yet: the menu shows them disabled, saying so ([`SOON`]).

use kizuna_client_core::backend::{ChannelId, MessageId, PersonId, ReactorsQuery, SavedChange};
use kizuna_client_engine::{ConversationIntent, Engine, IdentityIntent, Intent, MessagingIntent};

use super::{AddReaction, ChannelArgs, Content, MessageRow};
use crate::body::{Block, Mention, Span};

/// The hover toolbar's and the menu's name for screen readers.
pub const MESSAGE_ACTIONS: &str = "Message actions";
/// The quick reactions menu (§8.8.5), and the More menu's item.
pub const ADD_REACTION: &str = "Add a reaction";
/// The last item of the quick reactions: the full picker.
pub const MORE_EMOJI: &str = "More emoji…";
pub const REPLY: &str = "Reply";
pub const REPLY_IN_THREAD: &str = "Reply in thread";
pub const EDIT: &str = "Edit";
/// The hover toolbar's `dots`.
pub const MORE: &str = "More actions";
pub const PIN: &str = "Pin to channel";
pub const UNPIN: &str = "Unpin";
pub const SAVE: &str = "Save for later";
pub const UNSAVE: &str = "Remove from saved";
pub const COPY_TEXT: &str = "Copy text";
pub const VIEW_PROFILE: &str = "View profile";
pub const DELETE: &str = "Delete message";
/// A failed send's first item.
pub const RETRY: &str = "Retry sending";
/// The heading over it.
pub const NOT_SENT: &str = "Couldn't send";
pub const COPY_LINK: &str = "Copy link";
pub const MARK_UNREAD: &str = "Mark unread";
pub const FORWARD: &str = "Forward";
/// Why Copy link, Mark unread and Forward are disabled (§10.3: a disabled control says why).
pub const SOON: &str = "Coming soon: the server can't do this yet.";
/// Why Reply (and Reply in thread) are disabled where you can't post.
pub const CANT_POST: &str = "You can't post in this channel.";
/// Why Edit is disabled on someone else's message.
pub const NOT_YOURS: &str = "You can only edit your own messages.";
/// Why Delete is disabled.
pub const CANT_DELETE: &str = "You can only delete your own messages.";
/// Why Pin is disabled.
pub const CANT_PIN: &str = "You can't pin messages in this channel.";
/// Why Edit is refused for a message whose words the composer can't keep.
pub const CANT_EDIT: &str = "This message can't be edited here.";
/// The delete confirmation (§9.9 alert dialog; v1's words).
pub const DELETE_TITLE: &str = "Delete this message?";
pub const DELETE_BODY: &str =
    "It will be gone for everyone in the conversation. This can't be undone.";
pub const CANCEL: &str = "Cancel";
/// Said politely once the text is on the clipboard.
pub const COPIED: &str = "Copied the message's text.";
/// Said politely while a thread is being started.
pub const STARTING_THREAD: &str = "Starting a thread…";
/// Said when starting a thread failed.
pub const THREAD_FAILED: &str = "Couldn't start the thread. Try again.";

/// The thread a message offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadOffer {
    /// Inside a thread: threads don't nest, so no Reply in thread.
    None,
    /// The thread under it: opening it.
    Open(ChannelId),
    /// None yet: starting one (`ConversationIntent::CreateThread`), then opening it.
    Start,
}

/// What you may do with one message, now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageActions {
    pub message: MessageId,
    /// The channel it is in.
    pub channel: ChannelId,
    pub author: PersonId,
    /// "Mei Chen": View profile's second line.
    pub author_name: String,
    pub yours: bool,
    /// You may post here (Reply, and starting a thread).
    pub reply: bool,
    pub thread: ThreadOffer,
    pub react: AddReaction,
    /// Yours, where you may post (the server's edit needs post): Edit is enabled (the composer
    /// may still find words it can't keep). Otherwise it shows disabled, saying why
    /// ([`MessageActions::edit_refusal`]).
    pub edit: bool,
    /// Yours, or anyone's where you're known to manage messages: Delete is enabled. Otherwise
    /// it shows disabled, saying [`CANT_DELETE`].
    pub delete: bool,
    pub pinned: bool,
    /// You may pin or unpin here.
    pub pin: bool,
    pub saved: bool,
    /// Its words as Copy text puts them on the clipboard: lines kept, mentions by name.
    pub text: String,
}

impl MessageActions {
    /// Why Edit is disabled, if it is: someone else's ([`NOT_YOURS`]), or yours where you can't
    /// post ([`CANT_POST`]).
    #[must_use]
    pub const fn edit_refusal(&self) -> Option<&'static str> {
        if self.edit {
            None
        } else if self.yours {
            Some(CANT_POST)
        } else {
            Some(NOT_YOURS)
        }
    }

    /// Pin it, or unpin it if it is pinned.
    #[must_use]
    pub fn pin_intent(&self) -> Intent {
        Intent::Messaging(MessagingIntent::Pin {
            channel: self.channel,
            message: self.message,
            pinned: !self.pinned,
        })
    }

    /// Save it for later (no reminder), or take it out of your saved list if it is there;
    /// checked at `now_ms`.
    #[must_use]
    pub fn save_intent(&self, now_ms: i64) -> Intent {
        let change = SavedChange {
            channel: self.channel,
            message: self.message,
            saved: !self.saved,
            remind_at_ms: None,
            done: false,
        };
        Intent::Messaging(MessagingIntent::SetSaved { change, now_ms })
    }

    /// Delete it (asked first, §9.9).
    #[must_use]
    pub const fn delete_intent(&self) -> Intent {
        Intent::Messaging(MessagingIntent::Delete {
            channel: self.channel,
            message: self.message,
        })
    }

    /// Start the thread under it (none yet: [`ThreadOffer::Start`]).
    #[must_use]
    pub const fn thread_intent(&self) -> Intent {
        Intent::Conversation(ConversationIntent::CreateThread {
            channel: self.channel,
            message: self.message,
        })
    }
}

/// Who reacted with `emoji` to `message` in `channel`: the first page (the tooltip names at
/// most [`super::reactors::NAMED_MAX`]).
#[must_use]
pub fn reactors_intent(channel: ChannelId, message: MessageId, emoji: &str) -> Intent {
    Intent::Messaging(MessagingIntent::FetchReactors {
        query: ReactorsQuery {
            channel,
            message,
            emoji: emoji.to_owned(),
            after: None,
            limit: 0,
        },
    })
}

/// The people among `reactors` the people cache can't name yet, to fetch (none: `None`).
#[must_use]
pub fn unknown_people(engine: &Engine, reactors: &[PersonId]) -> Option<Intent> {
    let people: Vec<PersonId> = reactors
        .iter()
        .copied()
        .filter(|id| engine.people().get(*id).is_none())
        .collect();
    (!people.is_empty()).then_some(Intent::Identity(IdentityIntent::FetchProfiles {
        people,
        again: false,
    }))
}

/// Whether you may post in `args`' channel (offered where it isn't known: the server decides).
#[must_use]
pub fn may_post(engine: &Engine, args: &ChannelArgs) -> bool {
    allowed(engine, args, POST)
}

/// Whether you manage messages in `args`' channel, known for sure: deleting someone else's
/// message is never offered on a guess (a DM has no one who manages it).
fn manages(engine: &Engine, args: &ChannelArgs) -> bool {
    args.workspace.is_some_and(|ws| {
        engine
            .access()
            .may_in(ws, args.channel, MANAGE_MESSAGES)
            .is_yes()
    })
}

/// The channel permissions the actions take (`CHANNEL_PERMISSIONS`).
const POST: &str = "post";
const PIN_PERMISSION: &str = "pin";
const MANAGE_MESSAGES: &str = "manage_messages";

/// Whether you may do `permission` in `args`' channel: a DM (no workspace) is the server's to
/// check, and so is a channel whose rights aren't known here yet (offered).
pub(super) fn allowed(engine: &Engine, args: &ChannelArgs, permission: &str) -> bool {
    args.workspace.is_none_or(|ws| {
        let access = engine.access();
        let listed = access
            .permissions(ws)
            .is_some_and(|p| p.channels.iter().any(|c| c.channel == args.channel));
        !listed || access.may_in(ws, args.channel, permission).is_yes()
    })
}

/// What you may do with `row`, a message of `args`' channel (`in_thread`: shown among a
/// thread's replies, where threads don't nest). `None` for a row with no actions: a tombstone,
/// a message that can't be read, one of yours on its way.
#[must_use]
pub fn message_actions(
    engine: &Engine,
    args: &ChannelArgs,
    row: &MessageRow,
    in_thread: bool,
) -> Option<MessageActions> {
    let message = row.id.filter(|_| row.actions)?;
    let Content::Form(form) = &row.content else {
        return None;
    };
    let reply = may_post(engine, args);
    let thread = if in_thread {
        ThreadOffer::None
    } else {
        let known = row
            .thread
            .as_ref()
            .map(|t| t.thread)
            .or_else(|| engine.threads().under(message).map(|t| t.id))
            .or_else(|| engine.messages().thread(message).map(|t| t.thread));
        known.map_or(ThreadOffer::Start, ThreadOffer::Open)
    };
    let yours = row.author.you;
    Some(MessageActions {
        message,
        channel: args.channel,
        author: row.author.id,
        author_name: row.author.name.clone(),
        yours,
        reply,
        thread,
        react: row.react.clone(),
        edit: yours && reply,
        delete: yours || manages(engine, args),
        pinned: row.pinned,
        pin: allowed(engine, args, PIN_PERMISSION),
        saved: row.saved,
        text: copy_text(form.blocks(), row),
    })
}

/// A body's words for the clipboard: each block on its own line (a code block's lines as they
/// are), mentions as their words ("@Mei Chen"), spoilers included (copying is the reader's
/// choice).
fn copy_text(blocks: &[Block], row: &MessageRow) -> String {
    let mention = |m: Mention| {
        row.mentions
            .iter()
            .find(|n| n.mention == m)
            .map_or_else(String::new, |n| n.words.clone())
    };
    let mut lines: Vec<String> = Vec::new();
    for block in blocks {
        if let Block::Code { text, .. } = block {
            lines.push(text.clone());
            continue;
        }
        for line in block.lines() {
            let mut out = String::new();
            for span in line {
                match span {
                    Span::Text { text, .. } => out.push_str(text),
                    Span::Mention(m) => out.push_str(&mention(*m)),
                }
            }
            lines.push(out);
        }
    }
    lines.join("\n")
}
