//! The channel's small formatters: counts in words, a line cut to size,
//! the pills' words.

use crate::channel::words::{
    clip, count, grouped, new_messages, one_line, reactions_full, region, replies, start_of,
};

#[test]
fn counts_are_grouped_and_take_their_noun() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1_204), "1,204");
    assert_eq!(grouped(1_000_000), "1,000,000");
    assert_eq!(count(1, "reply", "replies"), "1 reply");
    assert_eq!(replies(0), "0 replies");
    assert_eq!(replies(1_204), "1,204 replies");
    assert_eq!(new_messages(1), "1 new message");
    assert_eq!(new_messages(12), "12 new messages");
}

#[test]
fn a_line_is_one_line_cut_to_size() {
    assert_eq!(one_line("  two\n\nlines\t here ", 100), "two lines here");
    assert_eq!(one_line("abcdef", 3), "abc…");
    assert_eq!(one_line("abc", 3), "abc", "exactly its size");
    assert_eq!(
        clip("日本語のテキスト".to_owned(), 3),
        "日本語…",
        "by characters"
    );
}

#[test]
fn the_lists_own_words() {
    assert_eq!(start_of(Some("general")), "This is the start of #general.");
    assert_eq!(start_of(None), "This is the start of this conversation.");
    assert_eq!(region(Some("general")), "Messages in #general");
    assert_eq!(region(None), "Messages");
    assert!(!reactions_full(19));
    assert!(reactions_full(20));
}
