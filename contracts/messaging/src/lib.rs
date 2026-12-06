//! Contract for messages (slice 6.1; docs/03 §5.5, docs/02 §9.1): the
//! protobuf payloads of the messaging commands and events on the WebSocket
//! gateway, from `proto/kizuna/messaging/v1/messages.proto` (the op table
//! is there), and the body rule both the apps and the server check.
//!
//! A session receives a channel's messages live once it subscribes to the
//! channel ([`SUBSCRIBE_CHANNELS`]); every member who can see a channel
//! hears that it moved on ([`CHANNEL_HEAD_ADVANCED`]) without the body.

/// Generated from `proto/kizuna/messaging/v1/messages.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.messaging.v1.rs"));
}

pub use generated::{
    AddReaction, Attachment, Block, BlockKind, Body, ChannelCursor, ChannelDelta, ChannelDeltas,
    ChannelHeadAdvanced, DeleteMessage, Deleted, Draft, DraftHead, DraftSaved, DraftUpdate,
    DraftUpdated, Drafts, EditMessage, Edited, FetchChannelDeltas, FetchDraft, FetchDrafts,
    FetchHistory, FetchReactions, FetchRevisions, History, Inline, Joined, Latest, MentionKind,
    MentionNode, Message as ChatMessage, MessageDeleted, MessageEdited, MessageKind, MessagePosted,
    MessageSent, Reacted, ReactionChanged, ReactionCount, Reactors, RemoveReaction, Revision,
    Revisions, RichText, Run, SendMessage, SubscribeChannels, Subscribed, SystemEvent, UpdateDraft,
    fetch_history, inline, system_event,
};
pub use prost::Message;

pub mod drafts;
pub mod edits;
pub mod formatting;
pub mod mentions;
pub mod reactions;
pub use mentions::{Asked, MENTIONS_MAX, TOO_MANY_MENTIONS, mentions};

/// `Command.type`: [`SubscribeChannels`] → [`Subscribed`] (signed in).
pub const SUBSCRIBE_CHANNELS: &str = "messaging.subscribe_channels";
/// `Command.type`: [`SendMessage`] → [`MessageSent`] (needs post).
pub const SEND_MESSAGE: &str = "messaging.send_message";
/// `Command.type`: [`FetchHistory`] → [`History`] (needs see; 6.2).
pub const FETCH_HISTORY: &str = "messaging.fetch_history";
/// `Command.type`: [`FetchChannelDeltas`] → [`ChannelDeltas`] (signed in;
/// 2.4: resync in one round trip).
pub const FETCH_CHANNEL_DELTAS: &str = "messaging.fetch_channel_deltas";
/// `Event.type`: [`MessagePosted`], to the channel's subscribers.
pub const MESSAGE_POSTED: &str = "messaging.message_posted";
/// `Event.type`: [`ChannelHeadAdvanced`], to members who can see the channel.
pub const CHANNEL_HEAD_ADVANCED: &str = "messaging.channel_head_advanced";
/// The `Any` type of a [`Subscribed`] reply.
pub const SUBSCRIBED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Subscribed";
/// The `Any` type of a [`MessageSent`] reply.
pub const MESSAGE_SENT_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.MessageSent";
/// The `Any` type of a [`History`] reply.
pub const HISTORY_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.History";
/// The `Any` type of a [`ChannelDeltas`] reply.
pub const CHANNEL_DELTAS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.ChannelDeltas";
/// The most cursors one [`FetchChannelDeltas`] carries (every channel the
/// app knows, across its workspaces).
pub const DELTAS_CURSORS_MAX: usize = 500;

/// The most messages one [`FetchHistory`] returns (the message list's page).
pub const HISTORY_PAGE_MAX: u32 = 120;
/// The answer without see in the channel (or it doesn't exist for them).
pub const CANNOT_READ: &str = "You can't read this channel.";
/// `around_id`, or a reply's `reply_to_id` (7.2), names no message in the
/// channel.
pub const NO_SUCH_MESSAGE: &str = "That message isn't here any more.";

/// The longest body, in characters (docs/01 §2.3).
pub const BODY_MAX: usize = 8_000;
/// The most channels one session subscribes to: the open conversations
/// plus the 20 most recently opened (catalog: `messaging.subscribe_channels`).
pub const SUBSCRIBE_MAX: usize = 24;

/// An empty (or blank) body.
pub const EMPTY_BODY: &str = "Write something first.";
/// A body over [`BODY_MAX`] characters.
pub const BODY_TOO_LONG: &str = "Keep the message to 8,000 characters or fewer.";
/// Asked to subscribe to more than [`SUBSCRIBE_MAX`] channels.
pub const TOO_MANY_CHANNELS: &str = "Too many channels at once.";
/// The answer without post in the channel (or it doesn't exist for them).
pub const CANNOT_POST: &str = "You can't post in this channel.";

/// Whether `c` is an invisible format character (Unicode category Cf) a
/// body may not carry. Refused: the bidi embeddings, overrides and
/// isolates (U+202A–202E, U+2066–2069, U+061C), which can make text read
/// differently from what it says, and the other invisible ones (zero-width
/// space, word joiner, soft hyphen, BOM, interlinear annotation, …),
/// which hide differences between look-alike text. Allowed, because real
/// text needs them: ZWNJ and ZWJ (U+200C, U+200D: emoji sequences, Indic
/// and Persian scripts), the left-to-right and right-to-left marks (U+200E,
/// U+200F: mixed-direction text; they reorder nothing beyond themselves),
/// and the tag characters (U+E0020–E007F: subdivision flags such as
/// Scotland's).
#[must_use]
pub fn hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
    )
}

/// A body as it is kept: trimmed of surrounding whitespace, 1 to
/// [`BODY_MAX`] characters, no control characters but newlines and tabs,
/// no hidden format characters ([`hidden_format`]).
///
/// # Errors
/// Blank, too long, or with other control or hidden characters.
pub fn body(raw: &str) -> Result<String, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(EMPTY_BODY);
    }
    if text.chars().count() > BODY_MAX {
        return Err(BODY_TOO_LONG);
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err("Remove the control characters from the message.");
    }
    if text.chars().any(hidden_format) {
        return Err("Remove the hidden characters from the message.");
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_follow_the_rules() {
        assert_eq!(body("  hello\nthere \n"), Ok("hello\nthere".to_owned()));
        assert_eq!(body(" \n\t "), Err(EMPTY_BODY));
        assert_eq!(
            body(&"é".repeat(BODY_MAX)).map(|b| b.chars().count()),
            Ok(BODY_MAX)
        );
        assert_eq!(body(&"a".repeat(BODY_MAX + 1)), Err(BODY_TOO_LONG));
        assert!(body("tab\tok").is_ok());
        assert!(body("bell\u{7}").is_err());
        assert!(body("nul\0").is_err());
    }

    #[test]
    fn hidden_characters_that_disguise_text_are_refused() {
        // Bidi overrides, embeddings and isolates: "txt.exe" shown as
        // "exe.txt" and the like.
        for c in ['\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}'] {
            assert!(body(&format!("invoice{c}txt.exe")).is_err(), "{c:?}");
        }
        for c in ['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{061C}'] {
            assert!(body(&format!("a{c}b")).is_err(), "{c:?}");
        }
        // Invisible ones that hide differences.
        for c in [
            '\u{200B}',
            '\u{2060}',
            '\u{00AD}',
            '\u{FEFF}',
            '\u{E0001}',
            '\u{FFF9}',
        ] {
            assert_eq!(
                body(&format!("pay{c}pal")),
                Err("Remove the hidden characters from the message."),
                "{c:?}"
            );
        }
    }

    #[test]
    fn joiners_marks_and_emoji_sequences_are_kept() {
        for text in [
            "👩\u{200D}💻",                                             // ZWJ emoji
            "👍🏽",                                                       // skin tone
            "❤\u{FE0F}",                     // variation selector (not Cf)
            "می\u{200C}خواهم",               // ZWNJ in Persian
            "क्\u{200D}ष",                    // ZWJ in Devanagari
            "שלום \u{200E}abc\u{200F} עולם", // LRM and RLM
            "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}", // Scotland's flag
        ] {
            assert_eq!(body(text), Ok(text.to_owned()), "{text:?}");
        }
    }

    #[test]
    fn payloads_round_trip() {
        let sent = SendMessage {
            channel_id: vec![7; 16],
            body: Some(Body {
                text: "hi".into(),
                rich: None,
            }),
            reply_to_id: vec![9; 16],
            attachment_ids: vec![vec![3; 16]],
        };
        assert_eq!(
            SendMessage::decode(sent.encode_to_vec().as_slice()).unwrap(),
            sent
        );
        let joined = ChatMessage {
            kind: MessageKind::System.into(),
            system: Some(SystemEvent {
                event: Some(system_event::Event::Joined(Joined {})),
            }),
            ..ChatMessage::default()
        };
        let back = ChatMessage::decode(joined.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back.kind(), MessageKind::System);
        assert!(back.body.is_none());
    }
}
