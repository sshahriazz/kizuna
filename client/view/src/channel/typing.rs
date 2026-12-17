//! Who else is typing in a conversation, as the line under its messages
//! says it (docs/04 §9.6 "Typing indicator"; a polite live region).

use kizuna_client_core::backend::{ChannelId, Moment};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::TypingLine;

use crate::ViewModel;

/// Which conversation, at which moment (the engine's clock, as polled:
/// each signal lasts until a moment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypingArgs {
    pub channel: ChannelId,
    pub now: Moment,
}

/// A piece of the typing line: a person's name, or the words between.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypingPiece {
    pub text: String,
    /// A person's name (drawn apart from the words).
    pub name: bool,
}

/// The typing line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TypingModel {
    /// "Mei Chen is typing…", "Mateo and Elena are typing…", "Several
    /// people are typing…"; `None`: nobody else is.
    pub text: Option<String>,
    /// The same line in pieces, names apart (empty: nobody).
    pub pieces: Vec<TypingPiece>,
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
        let Some(line) = engine.typing_line(args.channel, args.now) else {
            return Self::default();
        };
        let name = |id| TypingPiece {
            text: people.name(id),
            name: true,
        };
        let words = |text: &str| TypingPiece {
            text: text.to_owned(),
            name: false,
        };
        let pieces = match line {
            TypingLine::One(a) => vec![name(a), words(" is typing…")],
            TypingLine::Two(a, b) => vec![name(a), words(" and "), name(b), words(" are typing…")],
            TypingLine::Several => vec![words("Several people are typing…")],
        };
        Self {
            text: Some(line.words(|id| people.name(id))),
            pieces,
        }
    }
}
