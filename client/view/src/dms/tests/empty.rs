//! An empty conversation's words (G47): v1's, a DM by its title.

use std::sync::Arc;

use super::sample;
use crate::Window;
use crate::channel::{Calendar, ChannelArgs, Minute, empty_words, words as said_words};
use crate::tests::id;

#[test]
fn an_empty_conversation_says_v1s_words_a_dm_by_its_title() {
    let (e, _s) = sample();
    let args = |channel: &str, workspace| ChannelArgs {
        channel: id(channel),
        workspace,
        window: Window::top(50),
        now: Minute::of_unix_ms(0),
        calendar: Arc::new(Calendar::default()),
    };
    let one = empty_words(&e, &args("aiko", None), None);
    assert_eq!(one.headline, said_words::EMPTY);
    assert_eq!(one.headline, "No messages yet");
    assert_eq!(one.sentence, "This is the start of Aiko Tanaka. Say hello!");
    let group = empty_words(&e, &args("plans", None), None);
    assert_eq!(
        group.sentence,
        "This is the start of Mei Chen, Priya Nair. Say hello!"
    );
    // A channel by its name, never a DM's title; one not known yet: "this conversation".
    let channel = empty_words(&e, &args("general", Some(id("ws"))), Some("general"));
    assert_eq!(
        channel.sentence,
        "This is the start of #general. Say hello!"
    );
    let unknown = empty_words(&e, &args("unknown", None), None);
    assert_eq!(
        unknown.sentence,
        "This is the start of this conversation. Say hello!"
    );
}
