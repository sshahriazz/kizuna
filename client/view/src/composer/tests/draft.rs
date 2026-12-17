//! The draft: whole snapshots out, the newest one back.

use kizuna_client_core::backend::messaging::limits::DRAFT_UPDATE_MAX;
use kizuna_client_core::backend::{Command, DraftUpdate, MessagingCommand};
use kizuna_client_engine::Outcome;
use kizuna_rich_text::{Block, Fragment, Line, Marks, Mention};

use super::super::draft::{self, NotKept};
use super::{Desk, general, mei};

fn written(text: &str) -> Fragment {
    let mut line = Line::new(Block::Quote);
    line.push_text(text, &Marks::default());
    line.push_mention(Mention::user(mei().to_string(), "Mei Chen"));
    Fragment { lines: vec![line] }
}

#[test]
fn a_draft_goes_whole_and_comes_back_the_same() {
    let fragment = written("for ");
    let change = draft::change(general(), &fragment, 7).expect("kept");
    assert_eq!(change.channel, general());
    assert_eq!((change.replaces_seq, change.clear), (7, false));
    assert!(change.check().is_ok());
    let updates = [DraftUpdate {
        seq: 8,
        update: change.update,
    }];
    assert_eq!(
        draft::restored(&updates).map(|f| f.trimmed()),
        Some(fragment.trimmed())
    );
}

#[test]
fn only_the_newest_snapshot_is_read() {
    let older = draft::change(general(), &written("old "), 0).expect("kept");
    let newer = draft::change(general(), &written("new "), 1).expect("kept");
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
    assert_eq!(back.trimmed(), written("new ").trimmed());
}

#[test]
fn an_empty_composer_clears_the_draft() {
    let change = draft::change(general(), &Fragment::default(), 4).expect("kept");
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
}

#[test]
fn a_draft_too_big_isnt_kept() {
    // Text that doesn't compress much: every line different.
    let lines = (0..DRAFT_UPDATE_MAX / 16)
        .map(|n| {
            let mut line = Line::new(Block::Paragraph);
            line.push_text(
                &format!("{n:x}-{}", n.wrapping_mul(2_654_435_761)),
                &Marks::default(),
            );
            line
        })
        .collect();
    let big = Fragment { lines };
    assert_eq!(draft::change(general(), &big, 0), Err(NotKept::TooBig));
}

#[test]
fn the_change_goes_as_the_engines_intent() {
    let mut desk = Desk::new(vec![]);
    let change = draft::change(general(), &written("hi "), 0).expect("kept");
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
