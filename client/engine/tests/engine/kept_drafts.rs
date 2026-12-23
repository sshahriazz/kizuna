//! Drafts kept on this device until the server has them (G97): back after
//! a restart, gone once the server has them, another person's never shown,
//! wiped on signing out, bounded, damaged ones dropped, and kept in memory
//! where the store fails.

use kizuna_client_core::backend::Refusal;
use kizuna_client_engine::local_store::Table;
use kizuna_client_engine::{Intent, KeptDraft, MessagingIntent, Outcome, Topic};

use crate::kept_outbox::{Disk, Locked, bob, start, warnings};
use crate::support::*;

/// The most drafts, and the most bytes of one and of all (the module's).
const MOST: usize = 200;
const ONE: usize = 4 * 1024 * 1024;

fn draft(bytes: usize) -> KeptDraft {
    KeptDraft {
        bytes: vec![7; bytes],
        after_seq: 3,
        after_clear: true,
        written_at_ms: -5,
    }
}

fn keep(e: &mut Engine, channel: ChannelId, draft: Option<KeptDraft>) -> Outcome {
    let intent = MessagingIntent::KeepDraft { channel, draft };
    e.handle(Intent::Messaging(intent), at(1))
}

#[test]
fn a_draft_kept_offline_comes_back_after_a_restart_until_the_server_has_it() {
    let disk = Disk::default();
    let (mut e, script) = start(Status::Connecting, 1, account(), &disk);
    let general = ch("general");
    assert_eq!(keep(&mut e, general, Some(draft(5))), Outcome::Done);
    assert_eq!(keep(&mut e, general, Some(draft(5))), Outcome::Unchanged);
    assert_eq!(keep(&mut e, general, Some(draft(9))), Outcome::Done);
    assert!(script.take_sent().is_empty(), "nothing went to the server");
    assert_eq!(disk.drafts().len(), 1, "one, the latest");
    drop(e);

    let (mut e, _) = start(Status::Connecting, 2, account(), &disk);
    assert_eq!(e.kept_draft(general), Some(&draft(9)));
    assert_eq!(e.kept_draft_channels().collect::<Vec<_>>(), [general]);
    assert!(e.poll(at(1)).topics.contains(&Topic::Drafts), "views hear");

    assert_eq!(keep(&mut e, general, None), Outcome::Done);
    assert_eq!(keep(&mut e, general, None), Outcome::Unchanged);
    assert!(e.kept_draft(general).is_none() && disk.drafts().is_empty());
}

#[test]
fn another_person_never_gets_them_and_signing_out_wipes() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    keep(&mut e, ch("general"), Some(draft(5)));
    drop(e);

    let (mut e, _) = start(Status::Connecting, 2, bob(), &disk);
    assert!(e.kept_draft(ch("general")).is_none());
    assert!(disk.drafts().is_empty(), "dropped");
    assert!(warnings(&mut e).iter().any(|w| w.contains("someone else")));
    drop(e);

    let (mut e, _) = start(Status::Connecting, 3, account(), &disk);
    keep(&mut e, ch("general"), Some(draft(5)));
    assert_eq!(e.handle(Intent::SignOut, at(2)), Outcome::Done);
    e.poll(at(2));
    assert!(disk.wiped() && disk.drafts().is_empty());
    assert!(e.kept_draft(ch("general")).is_none(), "nor in memory");
}

#[test]
fn one_past_the_limits_is_refused_and_the_one_before_stays() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    let refused =
        |o: Outcome| matches!(o, Outcome::Refused(Refusal::Invalid(why)) if why.contains("draft"));
    keep(&mut e, ch("general"), Some(draft(5)));
    assert!(refused(keep(&mut e, ch("general"), Some(draft(ONE + 1)))));
    assert_eq!(e.kept_draft(ch("general")), Some(&draft(5)));

    // Four of the largest are all there is room for (with none beside).
    keep(&mut e, ch("general"), None);
    for n in 0..4 {
        let channel = ch(&format!("big-{n}"));
        assert_eq!(keep(&mut e, channel, Some(draft(ONE))), Outcome::Done);
    }
    assert!(refused(keep(&mut e, ch("general"), Some(draft(1)))));
    // Room again once the server has one.
    keep(&mut e, ch("big-0"), None);
    assert_eq!(keep(&mut e, ch("general"), Some(draft(1))), Outcome::Done);
}

#[test]
fn only_so_many_are_kept() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    for n in 0..MOST {
        let channel = ch(&format!("c{n}"));
        assert_eq!(keep(&mut e, channel, Some(draft(1))), Outcome::Done);
    }
    let more = keep(&mut e, ch("one more"), Some(draft(1)));
    assert!(matches!(more, Outcome::Refused(_)), "{more:?}");
    assert_eq!(keep(&mut e, ch("c0"), Some(draft(2))), Outcome::Done);
}

#[test]
fn a_damaged_one_is_dropped_and_the_others_come_back() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    keep(&mut e, ch("general"), Some(draft(5)));
    drop(e);
    let mut key = ada().as_bytes().to_vec();
    key.extend_from_slice(ch("random").as_bytes());
    disk.put_in(Table::Drafts, key, b"no");
    // One in the layout before this.
    let mut key = ada().as_bytes().to_vec();
    key.extend_from_slice(ch("design").as_bytes());
    disk.put_in(Table::Drafts, key, &[1; 30]);

    let (mut e, _) = start(Status::Connecting, 2, account(), &disk);
    assert_eq!(e.kept_draft_channels().collect::<Vec<_>>(), [ch("general")]);
    assert_eq!(disk.drafts().len(), 1);
    assert!(warnings(&mut e).iter().any(|w| w.contains("unreadable")));
}

#[test]
fn where_the_store_fails_they_last_as_long_as_the_app_runs() {
    let (mut e, _) = signed_in();
    // Typed before the store opened, which then can't be written.
    keep(&mut e, ch("general"), Some(draft(5)));
    assert!(!e.keep_outbox(Box::new(Locked), 0, at(0)));
    assert_eq!(e.kept_draft(ch("general")), Some(&draft(5)));
    assert_eq!(keep(&mut e, ch("random"), Some(draft(6))), Outcome::Done);
}

#[test]
fn one_typed_before_the_store_opened_wins_over_the_one_in_it() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    keep(&mut e, ch("general"), Some(draft(5)));
    drop(e);

    let script = Script::run(Status::Connecting, 2);
    let mode = Mode::Live {
        account: Some(account()),
    };
    let mut e = Engine::new(Box::new(script), mode);
    e.poll(at(0));
    keep(&mut e, ch("general"), Some(draft(8)));
    assert!(e.keep_outbox(Box::new(disk.clone()), 0, at(0)));
    assert_eq!(e.kept_draft(ch("general")), Some(&draft(8)));
    let [row] = &disk.drafts()[..] else {
        panic!("one row")
    };
    assert!(row.value.ends_with(&[7; 8]), "and is what is kept");
}

#[test]
fn an_older_one_never_replaces_a_newer() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    let general = ch("general");
    let at_ms = |bytes: usize, written_at_ms| KeptDraft {
        written_at_ms,
        ..draft(bytes)
    };
    assert_eq!(keep(&mut e, general, Some(at_ms(5, 200))), Outcome::Done);
    assert_eq!(
        keep(&mut e, general, Some(at_ms(6, 100))),
        Outcome::Unchanged
    );
    assert_eq!(e.kept_draft(general), Some(&at_ms(5, 200)));
    // As old as it, or newer: the one there goes.
    assert_eq!(keep(&mut e, general, Some(at_ms(7, 200))), Outcome::Done);
    assert_eq!(keep(&mut e, general, Some(at_ms(8, 300))), Outcome::Done);
    assert_eq!(disk.drafts().len(), 1);
}
