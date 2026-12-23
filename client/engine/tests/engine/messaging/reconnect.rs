//! Catching up on a reconnect (C22): one resync from where each channel
//! is, so new messages come back with the edits, deletes and threads made
//! while away; a gap the server can't give as deltas (too long, or older
//! than its log), or a resync that failed, catches up by pages after the
//! run, as before deltas.

use kizuna_client_core::backend::{
    ApiError, ChannelSaved, ErrorCode, HistoryAnchor, Lifecycle, SavedItem, SavedUpdate,
};
use kizuna_client_store::SavedMark;

use super::*;

/// Welcomed again: the resync asked (its id and cursors), and the history
/// pages asked with it.
fn reconnect(e: &mut Engine, script: &Script, now: u64) -> (CommandId, Vec<HistoryAnchor>) {
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(now));
    let mut resync = None;
    let mut pages = Vec::new();
    for (id, command) in script.take_sent() {
        match command {
            Command::Messaging(MessagingCommand::FetchChannelDeltas { cursors }) => {
                assert_eq!(
                    cursors,
                    [ChannelCursor {
                        channel: ch("general"),
                        last_seq: 3,
                        open: true,
                    }],
                    "from the end of the run"
                );
                assert!(resync.replace(id).is_none(), "one resync");
            }
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => pages.push(anchor),
            _ => {}
        }
    }
    (resync.expect("a resync"), pages)
}

/// The history pages asked since last asked.
fn pages(script: &Script) -> Vec<HistoryAnchor> {
    script
        .take_sent()
        .into_iter()
        .filter_map(|(_, c)| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => Some(anchor),
            _ => None,
        })
        .collect()
}

#[test]
fn a_reconnect_resyncs_and_brings_back_what_changed_meanwhile() {
    let (mut e, script) = opened();
    let general = ch("general");
    let (resync, asked) = reconnect(&mut e, &script, 2);
    assert!(asked.is_empty(), "no pages: {asked:?}");

    let mut edited = message("general", 1, id("mei"));
    edited.kind = MessageKind::Text("edited while away".into());
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("general", 5),
            messages: vec![message("general", 5, id("mei"))],
            reload: false,
            quoted: Vec::new(),
            updated: vec![edited],
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(resync, answer(MessagingReply::Deltas(deltas))));
    let topics = e.poll(at(3)).topics;
    assert!(topics.contains(&Topic::Messages(general)), "{topics:?}");
    let seqs: Vec<u64> = e.messages().get(general).iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 5]);
    assert_eq!(
        e.messages().get(general)[0].text(),
        Some("edited while away")
    );
    assert!(pages(&script).is_empty(), "the run reaches the head");
}

#[test]
fn a_gap_too_big_for_deltas_catches_up_by_pages() {
    let (mut e, script) = opened();
    let (resync, _) = reconnect(&mut e, &script, 2);
    // More happened than a page: the server says reload, with the head.
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("general", 400),
            messages: Vec::new(),
            reload: true,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(resync, answer(MessagingReply::Deltas(deltas))));
    e.poll(at(3));
    assert_eq!(pages(&script), [HistoryAnchor::After(3)]);
}

#[test]
fn a_failed_resync_catches_up_by_pages() {
    let (mut e, script) = opened();
    let (resync, _) = reconnect(&mut e, &script, 2);
    let refused = ApiError::new(ErrorCode::Invalid, messages::TOO_MANY_CHANNELS);
    script.say(Event::Reply(resync, Err(refused.into())));
    e.poll(at(3));
    assert_eq!(pages(&script), [HistoryAnchor::After(3)]);
}

/// Waking from sleep (C5.2) catches up the same way: nothing goes while
/// asleep or before the connection that opens on waking is welcomed, then
/// one resync from where each channel is.
#[test]
fn waking_from_sleep_resyncs() {
    let (mut e, script) = opened();
    e.handle(Intent::Lifecycle(Lifecycle::Suspend), at(2));
    script.say(Event::Status(Status::Suspended));
    e.poll(at(2));
    let later = 2 + 3_600_000;
    e.handle(Intent::Lifecycle(Lifecycle::Resume), at(later));
    script.say(Event::Status(Status::Connecting));
    e.poll(at(later));
    assert!(script.take_sent().is_empty(), "nothing before the welcome");
    let (_, pages) = reconnect(&mut e, &script, later + 1);
    assert!(pages.is_empty(), "no pages: {pages:?}");
}

/// Saves made elsewhere while away weren't pushed here: after a catch-up
/// every saved mark is unknown, never "not saved", until the resync
/// covers its message again (G37). Without the channel's whole list (more
/// saved there than `SAVED_IN_CHANNEL_MAX`, or an older server) only the
/// delta's messages are.
#[test]
fn a_reconnect_leaves_saved_marks_unknown_until_covered() {
    let (mut e, script) = opened();
    for (seq, removed) in [(1, false), (2, true)] {
        script.say(Event::Pushed(Push::SavedUpdated(SavedUpdate {
            item: item(seq),
            removed,
            reminder: false,
        })));
    }
    e.poll(at(2));
    assert!(e.saved().mark(id("general-1")).is_saved());
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::NotSaved);

    let (resync, _) = reconnect(&mut e, &script, 3);
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::Unknown);
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Unknown);

    // The resync covers the edited one and the new one.
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("general", 5),
            messages: vec![message("general", 5, id("mei"))],
            reload: false,
            quoted: Vec::new(),
            updated: vec![message("general", 1, id("mei"))],
            threads: Vec::new(),
            saved: vec![item(1)],
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(resync, answer(MessagingReply::Deltas(deltas))));
    assert!(e.poll(at(4)).topics.contains(&Topic::Saved));
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::Saved(&item(1)));
    assert_eq!(e.saved().mark(id("general-5")), SavedMark::NotSaved);
    assert_eq!(
        e.saved().mark(id("general-2")),
        SavedMark::Unknown,
        "not covered: no whole list"
    );
}

fn item(seq: u64) -> SavedItem {
    SavedItem {
        channel: ch("general"),
        message: id(&format!("general-{seq}")),
        remind_at_ms: None,
        reminded_at_ms: None,
        done_at_ms: Some(4),
        saved_at_ms: 3,
    }
}

/// The resync lists every saved item of each open channel: every message
/// held of it is known again, the unmoved ones too; one pushed live
/// afterwards isn't saved.
#[test]
fn a_reconnect_s_whole_list_makes_every_held_message_known() {
    let (mut e, script) = opened();
    let (resync, _) = reconnect(&mut e, &script, 2);
    let deltas = ChannelDeltas {
        saved: vec![ChannelSaved {
            channel: ch("general"),
            items: vec![item(2)],
        }],
        ..ChannelDeltas::default()
    };
    script.say(Event::Reply(resync, answer(MessagingReply::Deltas(deltas))));
    assert!(e.poll(at(3)).topics.contains(&Topic::Saved));
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::NotSaved);
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Saved(&item(2)));
    assert_eq!(e.saved().mark(id("general-3")), SavedMark::NotSaved);

    script.say(Event::Pushed(Push::MessagePosted(
        Box::new(message("general", 4, id("mei"))),
        None,
    )));
    assert!(e.poll(at(4)).topics.contains(&Topic::Saved));
    assert_eq!(
        e.saved().mark(id("general-4")),
        SavedMark::NotSaved,
        "posted live"
    );
}
