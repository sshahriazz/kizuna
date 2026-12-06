//! Reactions (slice 7.3): the commands' names and limits, and what counts
//! as one emoji.

/// `Command.type`: `AddReaction` → `Reacted`.
pub const ADD_REACTION: &str = "messaging.add_reaction";
/// `Command.type`: `RemoveReaction` → `Reacted`.
pub const REMOVE_REACTION: &str = "messaging.remove_reaction";
/// `Command.type`: `FetchReactions` → `Reactors`.
pub const FETCH_REACTIONS: &str = "messaging.fetch_reactions";
/// `Event.type`: `ReactionChanged`.
pub const REACTION_ADDED: &str = "messaging.reaction_added";
/// `Event.type`: `ReactionChanged`.
pub const REACTION_REMOVED: &str = "messaging.reaction_removed";
/// `Reacted` as the reply's `Any`.
pub const REACTED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Reacted";
/// `Reactors` as the reply's `Any`.
pub const REACTORS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Reactors";

/// The most different emoji on one message (as Discord).
pub const REACTIONS_MAX: usize = 20;
/// The most characters (code points) in one emoji: the longest
/// sequences (families, flags with tags) fit.
pub const EMOJI_MAX: usize = 16;
/// The most reactors one page gives.
pub const REACTORS_PAGE_MAX: u32 = 100;
/// A page when none is asked for.
pub const REACTORS_PAGE_DEFAULT: u32 = 25;

/// Without react in the channel (or no such channel: the same answer).
pub const CANNOT_REACT: &str = "You can't react in this channel.";
/// A new emoji on a message that has [`REACTIONS_MAX`].
pub const TOO_MANY_REACTIONS: &str = "This message has as many reactions as it can.";
/// Not one emoji.
pub const NOT_AN_EMOJI: &str = "Choose an emoji.";

/// `s` if it can be one emoji: 1 to [`EMOJI_MAX`] characters, no spaces
/// or control characters, and not plain text (at least one character
/// outside ASCII; keycaps like 1️⃣ carry U+20E3). Custom emoji (`c:<id>`)
/// come later.
///
/// # Errors
/// [`NOT_AN_EMOJI`].
pub fn emoji(s: &str) -> Result<&str, &'static str> {
    let n = s.chars().count();
    let fits = (1..=EMOJI_MAX).contains(&n);
    let clean = s.chars().all(|c| !c.is_whitespace() && !c.is_control());
    let not_text = !s.is_ascii();
    if fits && clean && not_text {
        Ok(s)
    } else {
        Err(NOT_AN_EMOJI)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_emoji_is_taken_and_text_is_not() {
        for ok in ["👍", "🎉", "1️⃣", "👨‍👩‍👧‍👦", "🏳️‍🌈", "❤️"]
        {
            assert_eq!(emoji(ok), Ok(ok), "{ok}");
        }
        for bad in ["", "ok", "c:123", "👍 👍", "\u{7}👍", &"👍".repeat(17)] {
            assert_eq!(emoji(bad), Err(NOT_AN_EMOJI), "{bad:?}");
        }
    }
}
