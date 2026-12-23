//! Two drafts of one conversation: the one changed last goes on, and what
//! was typed without seeing the other goes after it.

use kizuna_client_core::backend::DraftHead;
use kizuna_rich_text::{Block, Fragment, Inline, Line, Marks, Mention};

use super::super::draft::{Draft, ReplyTo};
use super::super::newest::{Later, Typed, both, later};
use super::{general, mei, mid};

/// Typed from 900 to 1,000, over the server's number 4.
const TYPED: Typed = Typed {
    after_seq: 4,
    after_clear: false,
    began_ms: None,
    first_ms: Some(900),
    last_ms: 1_000,
    unheard_ms: None,
};

fn head(last_seq: u64, updated_at_ms: i64) -> DraftHead {
    DraftHead {
        channel: general(),
        workspace: None,
        last_seq,
        cleared_seq: 0,
        empty: false,
        updated_at_ms,
    }
}

fn emptied(updated_at_ms: i64) -> DraftHead {
    DraftHead {
        cleared_seq: 4,
        empty: true,
        ..head(4, updated_at_ms)
    }
}

#[test]
fn the_draft_changed_last_wins() {
    assert_eq!(later(&TYPED, None), Later::Here);
    // The one it was written after, and one changed as it was typed.
    assert_eq!(later(&TYPED, Some(&head(4, 2_000))), Later::Here);
    assert_eq!(later(&TYPED, Some(&head(5, 950))), Later::Here);
    assert_eq!(later(&TYPED, Some(&head(5, 2_000))), Later::Elsewhere);
    // Emptied there since: the number stays.
    assert_eq!(later(&TYPED, Some(&emptied(2_000))), Later::Elsewhere);
    assert_eq!(later(&TYPED, Some(&emptied(950))), Later::Here);
    // Written after it was emptied: nothing changed, whatever the clocks say.
    let after = Typed {
        after_clear: true,
        ..TYPED
    };
    assert_eq!(later(&after, Some(&emptied(2_000))), Later::Here);
    // Not typed in here since.
    let untouched = Typed {
        first_ms: None,
        ..TYPED
    };
    assert_eq!(later(&untouched, Some(&head(5, 1))), Later::Elsewhere);
}

#[test]
fn words_of_an_earlier_run_and_a_send_count_from_when_they_were_written() {
    let began = |began, first_ms| Typed {
        began_ms: Some(began),
        first_ms,
        ..TYPED
    };
    let theirs = head(5, 500);
    assert_eq!(later(&began(600, None), Some(&theirs)), Later::Here);
    assert_eq!(later(&began(600, Some(900)), Some(&theirs)), Later::Here);
    assert_eq!(later(&began(400, None), Some(&theirs)), Later::Elsewhere);
    // Theirs is newer than the old words, and older than what was typed on.
    assert_eq!(later(&began(400, Some(900)), Some(&theirs)), Later::Both);
}

#[test]
fn what_was_typed_without_seeing_the_newer_draft_goes_after_it() {
    // It was there before the first key.
    assert_eq!(later(&TYPED, Some(&head(5, 800))), Later::Both);
    let unheard = |before| Typed {
        unheard_ms: Some(before),
        ..TYPED
    };
    // Typed before the server answered: whatever its clock says.
    for at in [800, 950, 2_000] {
        assert_eq!(later(&unheard(i64::MIN), Some(&head(5, at))), Later::Both);
    }
    // Typed offline too, later than the other changed: the newest already.
    assert_eq!(later(&unheard(960), Some(&head(5, 950))), Later::Here);
    assert_eq!(later(&unheard(940), Some(&head(5, 950))), Later::Both);
}

fn plain(text: &str) -> Draft {
    Draft {
        words: Fragment::from_plain(text),
        reply_to: None,
    }
}

fn joined(base: &str, mine: &str, theirs: &str) -> String {
    let both = both(&plain(base), &plain(mine), &plain(theirs));
    both.words.plain_text()
}

#[test]
fn only_what_was_typed_here_is_added() {
    assert_eq!(joined("hello", "hellox", "a paragraph"), "a paragraph\nx");
    assert_eq!(joined("hello", "hello there", ""), "there");
    assert_eq!(joined("", "one\ntwo", "theirs\n"), "theirs\none\ntwo");
    assert_eq!(joined("a", "a\nb", "theirs"), "theirs\nb");
    // Changed inside: the words changed, whole.
    assert_eq!(joined("a cat sat", "a cut sat", "theirs"), "theirs\ncut");
    assert_eq!(joined("a sat", "a cat sat", "theirs"), "theirs\ncat");
    // Taken away, or a space: nothing to add.
    assert_eq!(joined("hello there", "hello", "theirs"), "theirs");
    assert_eq!(joined("hello", "", "theirs"), "theirs");
    assert_eq!(joined("hello", "hello ", "theirs"), "theirs");
    assert_eq!(joined("hello", "hello", "theirs"), "theirs");
}

#[test]
fn a_mention_a_list_and_the_reply_chosen_here_stay() {
    let mut item = Line::new(Block::Quote);
    item.push_text("for ", &Marks::default());
    let base = Draft {
        words: Fragment {
            lines: vec![item.clone()],
        },
        reply_to: None,
    };
    let mention = Mention::user(mei().to_string(), "Mei Chen");
    item.push_mention(mention.clone());
    let mine = Draft {
        words: Fragment { lines: vec![item] },
        reply_to: Some(ReplyTo {
            message: mid(4),
            author: mei(),
        }),
    };
    let theirs = Draft {
        reply_to: Some(ReplyTo {
            message: mid(5),
            author: mei(),
        }),
        ..plain("theirs")
    };
    let joined = both(&base, &mine, &theirs);
    assert_eq!(joined.reply_to, mine.reply_to);
    let last = joined.words.lines.last().expect("a line");
    assert_eq!(last.block, Block::Quote);
    assert_eq!(last.inlines, [Inline::Mention(mention)]);
    // None was chosen here: theirs.
    let kept = both(&base, &base, &theirs);
    assert_eq!(kept, theirs);
}
