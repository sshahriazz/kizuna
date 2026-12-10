//! Who else is typing in a conversation, as the line under its messages
//! says it (docs/04 §9.6 "Typing indicator"; a polite live region).

use kizuna_client_core::backend::{ChannelId, Moment};
use kizuna_client_engine::{Engine, Topic};

use crate::ViewModel;

/// Which conversation, at which moment (the engine's clock, as polled:
/// each signal lasts until a moment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypingArgs {
    pub channel: ChannelId,
    pub now: Moment,
}

/// The typing line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TypingModel {
    /// "Mei Chen is typing…", "Mateo and Elena are typing…", "Several
    /// people are typing…"; `None`: nobody else is.
    pub text: Option<String>,
}

impl ViewModel for TypingModel {
    type Args = TypingArgs;

    fn topics(_engine: &Engine, args: &TypingArgs) -> Vec<Topic> {
        // Who is typing; their names; who you are (left out).
        vec![
            Topic::Typing(args.channel),
            Topic::People,
            Topic::Connection,
        ]
    }

    /// The catalog's `typing_line`, in words: each person by the name
    /// their rows show.
    fn build(engine: &Engine, args: &TypingArgs) -> Self {
        let people = engine.people();
        Self {
            text: engine
                .typing_line(args.channel, args.now)
                .map(|line| line.words(|id| people.name(id))),
        }
    }
}
