//! The person's own lists (C22): saved messages, scheduled messages and
//! drafts; and held messages, a workspace's numbers, typing and search,
//! as the server answers them.

use super::conversation::theirs;
use super::sending::{Run, sent, subscribe};
use super::*;
use crate::backend::messaging::limits;
use crate::backend::{
    DraftChange, DraftUpdate, HeldMessage, HeldQuery, HeldStatus, Push, SavedChange, SavedQuery,
    ScheduledStatus, SearchQuery, messages,
};
use crate::mock::{ME_ID, person_id};

fn save(channel: ChannelId, message: crate::backend::MessageId) -> SavedChange {
    SavedChange {
        channel,
        message,
        saved: true,
        remind_at_ms: None,
        done: false,
    }
}

/// The saved page's messages, `done` or not.
fn saved(r: &mut Run, done: bool) -> Vec<crate::backend::MessageId> {
    match r.ok(MessagingCommand::FetchSaved(SavedQuery {
        done,
        ..SavedQuery::default()
    })) {
        MessagingReply::SavedPage(page) => page
            .entries
            .iter()
            .filter(|e| e.message.is_some())
            .map(|e| e.item.message)
            .collect(),
        other => panic!("saved, got {other:?}"),
    }
}

/// Slice 7.5: saved messages with reminders, done or not, and unsaved.
#[test]
fn saved_messages_are_reminded_done_and_unsaved() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    let (id, _, _) = sent(r.ok(say(general, "Read later")));
    let MessagingReply::Saved(update) = r.ok(MessagingCommand::SetSaved(save(general, id))) else {
        panic!("saved")
    };
    assert!(!update.removed && update.item.saved_at_ms > 0);
    assert_eq!(
        r.go(MessagingCommand::SetSaved(SavedChange {
            remind_at_ms: Some(1),
            ..save(general, id)
        }))
        .0,
        refused(ErrorCode::Invalid, limits::BAD_REMIND_AT),
        "a reminder in the past"
    );
    assert_eq!(
        r.go(MessagingCommand::SetSaved(save(general, foreign_id(3))))
            .0,
        refused(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE)
    );
    assert_eq!(
        r.go(MessagingCommand::SetSaved(save(foreign_id(7), id))).0,
        refused(ErrorCode::Forbidden, limits::CANNOT_SAVE)
    );
    let soon = r.b.now_ms + 3_600_000;
    let MessagingReply::Saved(reminded) = r.ok(MessagingCommand::SetSaved(SavedChange {
        remind_at_ms: Some(soon),
        ..save(general, id)
    })) else {
        panic!("saved")
    };
    assert_eq!(reminded.item.remind_at_ms, Some(soon));
    assert_eq!(saved(&mut r, false), [id]);

    r.ok(MessagingCommand::SetSaved(SavedChange {
        done: true,
        ..save(general, id)
    }));
    assert!(saved(&mut r, false).is_empty());
    assert_eq!(saved(&mut r, true), [id]);
    let MessagingReply::Saved(gone) = r.ok(MessagingCommand::SetSaved(SavedChange {
        saved: false,
        ..save(general, id)
    })) else {
        panic!("unsaved")
    };
    assert!(gone.removed);
    assert!(saved(&mut r, true).is_empty());
}

/// Slice 7.5: a scheduled message waits, moves and is cancelled.
#[test]
fn scheduled_messages_wait_move_and_are_cancelled() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    let schedule = |at| MessagingCommand::ScheduleMessage {
        channel: general,
        text: "Standup in 5".into(),
        formatted: None,
        send_at_ms: at,
    };
    let now = r.b.now_ms;
    assert_eq!(
        r.go(schedule(now)).0,
        refused(ErrorCode::Invalid, limits::BAD_SEND_AT),
        "not a minute ahead"
    );
    let at = r.b.now_ms + 3_600_000;
    let MessagingReply::Scheduled(made) = r.ok(schedule(at)) else {
        panic!("scheduled")
    };
    assert_eq!(
        (made.status, made.text.as_deref(), made.send_at_ms),
        (ScheduledStatus::Scheduled, Some("Standup in 5"), at)
    );
    let later = at + 60_000;
    let MessagingReply::Scheduled(moved) = r.ok(MessagingCommand::RescheduleMessage {
        id: made.id,
        send_at_ms: later,
    }) else {
        panic!("moved")
    };
    assert_eq!(moved.send_at_ms, later);
    assert_eq!(
        r.ok(MessagingCommand::FetchScheduled),
        MessagingReply::ScheduledList(vec![moved])
    );
    let MessagingReply::Scheduled(cancelled) =
        r.ok(MessagingCommand::CancelScheduledMessage { id: made.id })
    else {
        panic!("cancelled")
    };
    assert_eq!(cancelled.status, ScheduledStatus::Cancelled);
    assert_eq!(
        r.ok(MessagingCommand::FetchScheduled),
        MessagingReply::ScheduledList(Vec::new())
    );
    assert_eq!(
        r.go(MessagingCommand::CancelScheduledMessage { id: made.id })
            .0,
        refused(ErrorCode::NotFound, limits::NOT_SCHEDULED)
    );
}

/// Slice 6.4: a draft is its updates; a snapshot replaces those before
/// it; clearing empties it.
#[test]
fn drafts_keep_updates_snapshots_replace_and_clearing_empties() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    let change = |update: &[u8], replaces_seq, clear| {
        MessagingCommand::UpdateDraft(DraftChange {
            channel: general,
            update: update.to_vec(),
            replaces_seq,
            clear,
        })
    };
    assert_eq!(
        r.go(change(&[], 0, false)).0,
        refused(ErrorCode::Invalid, limits::MALFORMED)
    );
    for (update, seq) in [([1u8], 1), ([2u8], 2)] {
        assert_eq!(
            r.ok(change(&update, 0, false)),
            MessagingReply::DraftSaved {
                seq,
                compact: false
            }
        );
    }
    r.ok(change(&[9], 2, false));
    let MessagingReply::Draft(draft) = r.ok(MessagingCommand::FetchDraft {
        channel: general,
        after_seq: 0,
    }) else {
        panic!("the draft")
    };
    assert_eq!(
        draft.updates,
        [DraftUpdate {
            seq: 3,
            update: vec![9]
        }],
        "the snapshot replaced both"
    );
    let head = draft.head.expect("its head");
    assert_eq!((head.last_seq, head.empty), (3, false));
    assert_eq!(
        r.ok(MessagingCommand::FetchDrafts),
        MessagingReply::Drafts(vec![head])
    );
    r.ok(change(&[], 0, true));
    let MessagingReply::Draft(cleared) = r.ok(MessagingCommand::FetchDraft {
        channel: general,
        after_seq: 0,
    }) else {
        panic!("the draft")
    };
    let head = cleared.head.expect("its head");
    assert!(cleared.updates.is_empty() && head.empty);
    assert_eq!(
        (head.last_seq, head.cleared_seq),
        (3, 3),
        "cleared at its number, never reused"
    );
    // Nothing left: nothing to clear.
    assert_eq!(
        r.ok(change(&[], 0, true)),
        MessagingReply::DraftSaved {
            seq: 0,
            compact: false
        }
    );
}

/// Slice 10.4: a moderator sees what was held and approves it (posted as
/// its author's) or rejects it, once; slice 4.6: the workspace's numbers
/// are its Admins'.
#[test]
fn held_messages_are_reviewed_once_and_numbers_are_for_admins() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let club = theirs(&mut r.b, &mine, 2, 3);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let mei = person_id("mei");
    let held = HeldMessage {
        id: foreign_id(40),
        workspace: mine.id,
        channel: general,
        author: mei,
        text: Some("hello there".into()),
        reply_to: None,
        matched: "there".into(),
        status: HeldStatus::Pending,
        held_at_ms: 1,
        decided_by: None,
        decided_at_ms: None,
        reason: String::new(),
        message: None,
    };
    r.b.kept.held.push(held.clone());
    let query = HeldQuery {
        workspace: mine.id,
        after: None,
        limit: 0,
    };
    let MessagingReply::HeldPage(page) = r.ok(MessagingCommand::FetchHeldMessages(query)) else {
        panic!("held")
    };
    assert_eq!((page.held, page.more, page.total), (vec![held], false, 1));
    let review = |id| MessagingCommand::ReviewHeldMessage {
        id,
        approve: true,
        reason: String::new(),
    };
    let (got, pushes) = r.go(review(foreign_id(40)));
    let Ok(Reply::Messaging(MessagingReply::Held(decided))) = got else {
        panic!("reviewed: {got:?}")
    };
    assert_eq!(
        (decided.status, decided.decided_by),
        (HeldStatus::Approved, Some(ME_ID))
    );
    // Mei hears the review on her sessions, the reviewer only on their
    // others.
    let [Push::MessagePosted(m, None), Push::ChannelHeadAdvanced(_)] = pushes.as_slice() else {
        panic!("posted as Mei's: {pushes:?}")
    };
    assert_eq!(
        (Some(m.id), m.author_id, m.text()),
        (decided.message, mei, Some("hello there"))
    );
    assert_eq!(
        r.go(review(foreign_id(40))).0,
        refused(ErrorCode::Invalid, limits::REVIEWED_ALREADY)
    );
    assert_eq!(
        r.go(review(foreign_id(41))).0,
        refused(ErrorCode::Forbidden, limits::NO_REVIEW)
    );

    let MessagingReply::WorkspaceStats(stats) =
        r.ok(MessagingCommand::FetchWorkspaceStats { workspace: mine.id })
    else {
        panic!("numbers")
    };
    assert_eq!(
        (
            stats.workspace,
            stats.messages_this_week,
            stats.channel_count
        ),
        (mine.id, 1, 2)
    );
    assert_eq!(
        r.go(MessagingCommand::FetchWorkspaceStats { workspace: club.id })
            .0,
        refused(ErrorCode::Forbidden, limits::NO_STATS)
    );
}

/// Slices 8.2 and 12.2: typing where the person may post; search finds
/// words (a typo allowed) with a snippet and its highlights.
#[test]
fn typing_is_heard_and_search_finds_words() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    assert_eq!(
        r.ok(MessagingCommand::StartTyping { channel: general }),
        MessagingReply::Typed
    );
    assert_eq!(
        r.go(MessagingCommand::StartTyping {
            channel: foreign_id(7)
        })
        .0,
        refused(ErrorCode::Forbidden, messages::CANNOT_POST)
    );
    let (id, _, _) = sent(r.ok(say(general, "Release notes are ready")));
    sent(r.ok(say(general, "Lunch?")));
    let search = |query: &str| {
        MessagingCommand::SearchMessages(SearchQuery {
            query: query.into(),
            workspace: Some(mine.id),
            ..SearchQuery::default()
        })
    };
    let MessagingReply::Matches(found) = r.ok(search("relase")) else {
        panic!("matches")
    };
    let hits: Vec<_> = found
        .hits
        .iter()
        .map(|h| (h.message.id, h.snippet.as_str(), h.highlights.clone()))
        .collect();
    assert_eq!(hits, [(id, "Release notes are ready", vec![(0, 7)])]);
    assert_eq!(
        r.go(search("   ")).0,
        refused(ErrorCode::Invalid, limits::NOTHING_TO_FIND)
    );
}
