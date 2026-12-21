//! What an empty conversation says (docs/04 §9.8 "Empty state"; G47): a
//! channel "No messages yet. Say hello 👋" under its `hash`; a DM or a
//! group says whose conversation it starts, under the `dm` or `users`
//! glyph (the sample's DM: "This is the start of …"), never a channel's
//! words.

use kizuna_client_engine::Engine;

use super::{ChannelArgs, words};
use crate::dms;

/// Which conversation is empty: what its glyph is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmptyKind {
    /// A workspace's channel (or one not known yet): `hash`.
    #[default]
    Channel,
    /// A DM with one person: `dm`.
    Dm,
    /// A group DM: `users`.
    Group,
}

/// An empty conversation's words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmptyWords {
    pub kind: EmptyKind,
    /// "No messages yet. Say hello 👋".
    pub headline: String,
    /// A DM's: "This is the start of your conversation with Aiko Tanaka."
    pub sentence: Option<String>,
}

/// The words for `args`'s conversation while it has no messages.
#[must_use]
pub fn empty_words(engine: &Engine, args: &ChannelArgs) -> EmptyWords {
    let dm = args
        .workspace
        .is_none()
        .then(|| engine.dms().get(args.channel))
        .flatten();
    let Some(dm) = dm else {
        return EmptyWords {
            kind: EmptyKind::Channel,
            headline: words::EMPTY.to_owned(),
            sentence: None,
        };
    };
    let title = dms::title(engine, dm);
    let (kind, sentence) = if dm.group {
        (EmptyKind::Group, words::group_start(&title))
    } else {
        (EmptyKind::Dm, words::dm_start(&title))
    };
    EmptyWords {
        kind,
        headline: words::EMPTY.to_owned(),
        sentence: Some(sentence),
    }
}
