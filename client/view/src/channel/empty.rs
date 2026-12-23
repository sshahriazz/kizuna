//! What an empty conversation says (docs/04 §9.8 "Empty state"; G47), as
//! v1's did for every kind: "No messages yet" and "This is the start of
//! #general. Say hello!", a DM or a group named by its title ("This is
//! the start of Aiko Tanaka. Say hello!"), never a channel's name.

use kizuna_client_engine::Engine;

use super::{ChannelArgs, words};
use crate::dms;

/// An empty conversation's words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmptyWords {
    /// "No messages yet".
    pub headline: String,
    /// "This is the start of #general. Say hello!"
    pub sentence: String,
}

/// The words for `args`'s conversation while it has no messages;
/// `channel_name` is a workspace channel's name, when known.
#[must_use]
pub fn empty_words(engine: &Engine, args: &ChannelArgs, channel_name: Option<&str>) -> EmptyWords {
    let dm = args
        .workspace
        .is_none()
        .then(|| engine.dms().get(args.channel))
        .flatten();
    let title = match dm {
        Some(dm) => Some(dms::title(engine, dm)),
        None => channel_name.map(|name| format!("#{name}")),
    };
    EmptyWords {
        headline: words::EMPTY.to_owned(),
        sentence: words::empty_start(title.as_deref()),
    }
}
