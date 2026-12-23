//! The draft: whole snapshots out, the newest one back.

use kizuna_client_core::backend::messaging::limits::DRAFT_UPDATE_MAX;
use kizuna_client_core::backend::{Command, DraftChange, DraftHead, DraftUpdate, MessagingCommand};
use kizuna_client_engine::{KeptDraft, Outcome};
use kizuna_rich_text::{Block, Fragment, Line, Marks, Mention};

use super::super::draft::{self, Draft, Later, NotKept, ReplyTo};
use super::{Desk, general, mei, mid};

fn draft_of(words: Fragment) -> Draft {
    Draft {
        words,
        reply_to: None,
    }
}

fn change(draft: &Draft, last_seq: u64) -> Result<DraftChange, NotKept> {
    draft::change(general(), draft, &draft::pack(draft)?, last_seq)
}

fn written(text: &str) -> Fragment {
    let mut line = Line::new(Block::Quote);
    line.push_text(text, &Marks::default());
    line.push_mention(Mention::user(mei().to_string(), "Mei Chen"));
    Fragment { lines: vec![line] }
}

#[test]
fn a_draft_goes_whole_and_comes_back_the_same() {
    let mut draft = draft_of(written("for "));
    draft.reply_to = Some(ReplyTo {
        message: mid(4),
        author: mei(),
    });
    let change = change(&draft, 7).expect("kept");
    assert_eq!(change.channel, general());
    assert_eq!((change.replaces_seq, change.clear), (7, false));
    assert!(change.check().is_ok());
    let updates = [DraftUpdate {
        seq: 8,
        update: change.update,
    }];
    let back = draft::restored(&updates).expect("a draft");
    assert!(back.same(&draft), "{back:?}");
    assert_eq!(back.reply_to, draft.reply_to, "still a reply");
}

#[test]
fn only_the_newest_snapshot_is_read() {
    let older = change(&draft_of(written("old ")), 0).expect("kept");
    let newer = change(&draft_of(written("new ")), 1).expect("kept");
    let updates = [
        DraftUpdate {
            seq: 2,
            update: newer.update,
        },
        DraftUpdate {
            seq: 1,
            update: older.update,
        },
    ];
    let back = draft::restored(&updates).expect("a draft");
    assert_eq!(back.words.trimmed(), written("new ").trimmed());
    assert_eq!(back.reply_to, None);
}

#[test]
fn an_empty_composer_clears_the_draft() {
    let change = change(&Draft::default(), 4).expect("kept");
    assert!(change.clear && change.update.is_empty());
    assert_eq!(change.replaces_seq, 0);
    assert!(change.check().is_ok());
    assert_eq!(change, draft::cleared(general()));
}

#[test]
fn nothing_readable_restores_nothing() {
    assert_eq!(draft::restored(&[]), None);
    let junk = [DraftUpdate {
        seq: 1,
        update: vec![1, 2, 3],
    }];
    assert_eq!(draft::restored(&junk), None);
    assert_eq!(draft::unpack(&[1, 2, 3]), None);
}

#[test]
fn a_draft_too_big_isnt_kept() {
    // Text that doesn't compress much: every word different.
    let words: String = (0..DRAFT_UPDATE_MAX / 8)
        .map(|n| format!("{n:x}-{} ", n.wrapping_mul(2_654_435_761)))
        .collect();
    let mut line = Line::new(Block::Paragraph);
    line.push_text(&words, &Marks::default());
    let big = draft_of(Fragment { lines: vec![line] });
    assert_eq!(change(&big, 0), Err(NotKept::TooBig));
    // This device still keeps it whole.
    let bytes = draft::pack(&big).expect("written");
    assert!(draft::unpack(&bytes).expect("read").same(&big));
}

#[test]
fn a_reply_without_words_is_nothing_to_sync() {
    let reply = Draft {
        reply_to: Some(ReplyTo {
            message: mid(4),
            author: mei(),
        }),
        ..Draft::default()
    };
    assert!(change(&reply, 3).expect("cleared").clear);
    assert!(!reply.same(&Draft::default()), "but it is kept here");
}

#[test]
fn the_draft_changed_last_wins() {
    let kept = KeptDraft {
        after_clear: false,
        bytes: vec![],
        after_seq: 4,
        written_at_ms: 1_000,
    };
    let head = |last_seq, updated_at_ms| DraftHead {
        channel: general(),
        workspace: None,
        last_seq,
        cleared_seq: 0,
        empty: false,
        updated_at_ms,
    };
    assert_eq!(draft::later(&kept, None), Later::Here);
    // The one it was written after, and one changed before it was.
    assert_eq!(draft::later(&kept, Some(&head(4, 2_000))), Later::Here);
    assert_eq!(draft::later(&kept, Some(&head(5, 900))), Later::Here);
    assert_eq!(draft::later(&kept, Some(&head(5, 2_000))), Later::Elsewhere);
    // Emptied there since: the number stays.
    let emptied = |updated_at_ms| DraftHead {
        cleared_seq: 4,
        empty: true,
        ..head(4, updated_at_ms)
    };
    assert_eq!(draft::later(&kept, Some(&emptied(2_000))), Later::Elsewhere);
    assert_eq!(draft::later(&kept, Some(&emptied(900))), Later::Here);
    // Written after it was emptied: nothing changed, whatever the clocks say.
    let after = KeptDraft {
        after_clear: true,
        ..kept
    };
    assert_eq!(draft::later(&after, Some(&emptied(2_000))), Later::Here);
}

#[test]
fn the_change_goes_as_the_engines_intent() {
    let mut desk = Desk::new(vec![]);
    let change = change(&draft_of(written("hi ")), 0).expect("kept");
    let outcome = desk.handle(draft::intent(change.clone()));
    assert!(matches!(outcome, Outcome::Sent(_)), "{outcome:?}");
    let went = desk
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(_))));
    assert_eq!(
        went.map(|(_, c)| c),
        Some(Command::Messaging(MessagingCommand::UpdateDraft(change)))
    );
}
