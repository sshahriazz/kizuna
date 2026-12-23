//! Resume and resync (O1), scripted: a resumed connection fetches nothing
//! again (the server replays what was missed); one the server couldn't
//! resume resyncs in one round trip; pushes left out while down, and a
//! fetch that failed, are owed to the next welcome; a gap (an event or the
//! heartbeat shows it) waits out the grace, then just that channel is
//! asked for; signing in again forgets how the last caught up, and its
//! first welcome catches up in full even if the session resumed.

use kizuna_client_core::backend::{
    ApiError, DirectoryCommand, ErrorCode, HistoryAnchor, IdentityCommand, Refusal, ServerCode,
};
use kizuna_client_engine::{GAP_GRACE, SyncKind};

use super::*;

/// How a welcome after a blip says the session started.
fn welcomed(start: SessionStart) -> Event {
    Event::Welcome(ServerInfo {
        start,
        ..welcome(true)
    })
}

/// #general open (messages 1 to 3), welcomed once and caught up: nothing
/// on its way.
fn caught_up() -> (Engine, Script) {
    let (mut e, script) = opened();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    let resync = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchChannelDeltas { .. })
            )
            .then_some(id)
        })
        .expect("the first welcome resyncs");
    let nothing = ChannelDeltas {
        channels: Vec::new(),
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(
        resync,
        answer(MessagingReply::Deltas(nothing)),
    ));
    e.poll(at(1));
    script.take_sent();
    (e, script)
}

/// The connection drops at `now`.
fn drop_at(e: &mut Engine, script: &Script, now: u64) {
    script.say(Event::Status(Status::Reconnecting {
        attempt: 1,
        retry_at: at(now + 500),
    }));
    e.poll(at(now));
}

/// Welcomed again at `now` (`start`), and connected.
fn back(e: &mut Engine, script: &Script, start: SessionStart, now: u64) -> Vec<Topic> {
    script.say(welcomed(start));
    script.say(Event::Status(connected()));
    e.poll(at(now)).topics
}

/// The commands sent since last asked, by kind: (resyncs, others).
fn sent(script: &Script) -> (Vec<Vec<ChannelCursor>>, Vec<Command>) {
    let mut resyncs = Vec::new();
    let mut others = Vec::new();
    for (_, command) in script.take_sent() {
        match command {
            Command::Messaging(MessagingCommand::FetchChannelDeltas { cursors }) => {
                resyncs.push(cursors);
            }
            other => others.push(other),
        }
    }
    (resyncs, others)
}

fn pushed(seq: u64) -> Event {
    Event::Pushed(Push::MessagePosted(
        Box::new(message("general", seq, id("mei"))),
        None,
    ))
}

fn seqs(e: &Engine) -> Vec<u64> {
    e.messages()
        .get(ch("general"))
        .iter()
        .map(|m| m.seq)
        .collect()
}

#[path = "resume_alerts.rs"]
mod alerts;

#[test]
fn a_resumed_connection_fetches_nothing_again() {
    let (mut e, script) = caught_up();
    assert_eq!(e.last_sync(), None, "a first connection isn't a blip");
    drop_at(&mut e, &script, 2);
    let topics = back(&mut e, &script, SessionStart::Resumed, 3);
    assert!(topics.contains(&Topic::Connection), "{topics:?}");
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    let (resyncs, others) = sent(&script);
    assert!(resyncs.is_empty() && others.is_empty(), "{others:?}");

    // What was missed comes next, replayed, and follows on: no page, no
    // resync.
    script.say(pushed(4));
    e.poll(at(3));
    assert_eq!(seqs(&e), [1, 2, 3, 4]);
    let (resyncs, others) = sent(&script);
    assert!(resyncs.is_empty(), "{resyncs:?}");
    assert!(
        !others
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. }))),
        "{others:?}"
    );
}

#[test]
fn a_session_not_resumed_resyncs_in_one_round_trip() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    back(&mut e, &script, SessionStart::Resync, 3);
    assert_eq!(e.last_sync(), Some(SyncKind::Resynced));
    let (resyncs, others) = sent(&script);
    assert_eq!(
        resyncs,
        [vec![ChannelCursor {
            channel: ch("general"),
            last_seq: 3,
            open: true,
        }]],
        "one request for every channel"
    );
    assert!(
        !others
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. }))),
        "no pages: {others:?}"
    );
}

/// C11: pushes left out on their way while the connection was down: the
/// next welcome resyncs even if the session resumed.
#[test]
fn pushes_left_out_while_down_are_owed_to_the_next_welcome() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    script.say(Event::Resync);
    e.poll(at(2));
    assert_eq!(sent(&script).0.len(), 0, "nothing goes while down");
    back(&mut e, &script, SessionStart::Resumed, 3);
    assert_eq!(e.last_sync(), Some(SyncKind::Resynced));
    assert_eq!(sent(&script).0.len(), 1, "resynced");

    // Owed once: the next resume is a resume.
    drop_at(&mut e, &script, 4);
    back(&mut e, &script, SessionStart::Resumed, 5);
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    assert!(sent(&script).0.is_empty());

    // Connected, the server's word resyncs at once.
    script.say(Event::Resync);
    e.poll(at(6));
    assert_eq!(e.last_sync(), Some(SyncKind::Resynced));
    assert_eq!(sent(&script).0.len(), 1);
}

/// The cursors of the one fill expected: #general from its run's end.
fn general_from(last_seq: u64) -> Vec<Vec<ChannelCursor>> {
    vec![vec![ChannelCursor {
        channel: ch("general"),
        last_seq,
        open: true,
    }]]
}

/// docs/02 §9.2: a hole an event shows waits for the next event or the
/// grace, not for the heartbeat.
#[test]
fn a_gap_an_event_shows_is_asked_for_after_the_grace() {
    let (mut e, script) = opened();
    // 5 before 4 (published out of order): no page, no resync yet.
    script.say(pushed(5));
    e.poll(at(10));
    let (resyncs, others) = sent(&script);
    assert!(resyncs.is_empty() && others.is_empty(), "{others:?}");
    let due = at(10) + GAP_GRACE;
    assert!(e.next_wake().is_some_and(|w| w <= due), "woken by then");
    e.poll(at(10 + 1_999));
    assert!(sent(&script).0.is_empty(), "still waiting");
    // A heartbeat meanwhile doesn't start the grace again.
    script.say(Event::Heads(vec![(ch("general"), 5)]));
    e.poll(at(10 + 1_999));
    assert!(sent(&script).0.is_empty(), "still waiting");
    e.poll(due);
    assert_eq!(sent(&script).0, general_from(3), "only that channel");
    // Asked once: not again while it is on its way.
    e.poll(due + GAP_GRACE);
    assert!(sent(&script).0.is_empty());
}

/// The newest event lost: only the heartbeat's head shows it.
#[test]
fn a_gap_only_the_heartbeat_shows_is_asked_for_after_the_grace() {
    let (mut e, script) = opened();
    script.say(Event::Heads(vec![(ch("general"), 5)]));
    e.poll(at(20));
    let due = at(20) + GAP_GRACE;
    assert!(e.next_wake().is_some_and(|w| w <= due), "woken by then");
    e.poll(at(20 + 1_999));
    assert!(sent(&script).0.is_empty(), "still waiting");
    e.poll(due);
    assert_eq!(sent(&script).0, general_from(3));
}

#[test]
fn a_gap_that_closes_in_time_is_never_asked_for() {
    let (mut e, script) = opened();
    script.say(pushed(5));
    script.say(Event::Heads(vec![(ch("general"), 5)]));
    e.poll(at(10));
    script.say(pushed(4));
    e.poll(at(11));
    assert_eq!(seqs(&e), [1, 2, 3, 4, 5]);
    e.poll(at(10) + GAP_GRACE);
    assert!(sent(&script).0.is_empty(), "it came");

    // A head past the newest heard: the newest is missing; asked after
    // the grace, from the end of the run.
    script.say(Event::Heads(vec![(ch("general"), 6)]));
    e.poll(at(30));
    e.poll(at(30) + GAP_GRACE);
    assert_eq!(sent(&script).0, general_from(5));
}

/// A gap open across a blip gets the grace again from the welcome: the
/// replay may bring what is missing.
#[test]
fn a_gap_open_across_a_blip_waits_for_the_replay() {
    for replayed in [true, false] {
        let (mut e, script) = caught_up();
        script.say(pushed(5));
        script.say(Event::Heads(vec![(ch("general"), 5)]));
        e.poll(at(10));
        drop_at(&mut e, &script, 11);
        e.poll(at(10) + GAP_GRACE);
        assert!(sent(&script).0.is_empty(), "down: nothing is asked");
        back(&mut e, &script, SessionStart::Resumed, 3_000);
        e.poll(at(3_000 + 1_999));
        assert!(sent(&script).0.is_empty(), "still waiting");
        if replayed {
            script.say(pushed(4));
            e.poll(at(3_000 + 1_999));
            assert_eq!(seqs(&e), [1, 2, 3, 4, 5]);
        }
        e.poll(at(3_000) + GAP_GRACE);
        let fills = sent(&script).0;
        if replayed {
            assert!(fills.is_empty(), "it came: {fills:?}");
        } else {
            assert_eq!(fills, general_from(3));
        }
    }
}

/// A gap's fill that fails catches that channel up by pages.
#[test]
fn a_failed_fill_catches_up_by_pages() {
    let (mut e, script) = opened();
    script.say(Event::Heads(vec![(ch("general"), 4)]));
    e.poll(at(10));
    e.poll(at(10) + GAP_GRACE);
    let (fill, _) = sent_one(&script);
    script.say(Event::Reply(fill, Err(BackendError::NotUnderstood)));
    e.poll(at(3_000));
    let pages: Vec<HistoryAnchor> = script
        .take_sent()
        .into_iter()
        .filter_map(|(_, c)| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => Some(anchor),
            _ => None,
        })
        .collect();
    assert_eq!(pages, [HistoryAnchor::After(3)]);
}

#[test]
fn signing_out_forgets_how_the_last_connection_caught_up() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    back(&mut e, &script, SessionStart::Resumed, 3);
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    let topics = {
        e.handle(Intent::SignOut, at(4));
        e.poll(at(4)).topics
    };
    assert_eq!(e.last_sync(), None);
    assert!(topics.contains(&Topic::Connection), "{topics:?}");
    // Asleep and awake again changes nothing of it.
    e.handle(Intent::Lifecycle(Lifecycle::Suspend), at(5));
    assert_eq!(e.last_sync(), None);
}

/// Whether the catch-up a signed-in welcome does went out: the lists are
/// asked for again.
fn caught_up_again(others: &[Command]) -> bool {
    let has = |wanted: &Command| others.iter().any(|c| c == wanted);
    has(&Command::Directory(DirectoryCommand::FetchMyWorkspaces))
        && has(&Command::Identity(IdentityCommand::FetchPreferences))
}

/// Signing in again with the token the connection holds keeps its
/// session (the server resumes it), but the engine forgot everything it
/// held: the first welcome catches up in full.
#[test]
fn the_first_welcome_after_a_sign_in_catches_up_even_resumed() {
    let (mut e, script) = caught_up();
    e.handle(Intent::SignedIn { account: account() }, at(4));
    e.poll(at(4));
    script.take_sent();
    back(&mut e, &script, SessionStart::Resumed, 5);
    let (_, others) = sent(&script);
    assert!(caught_up_again(&others), "{others:?}");
    assert_eq!(e.last_sync(), None, "a first connection isn't a blip");

    // Once: the next resume is a resume.
    drop_at(&mut e, &script, 6);
    back(&mut e, &script, SessionStart::Resumed, 7);
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    let (resyncs, others) = sent(&script);
    assert!(resyncs.is_empty() && others.is_empty(), "{others:?}");
}

/// The catch-up a signed-in welcome started (sent since last asked)
/// answered: the channels' resync with nothing new, the workspaces with
/// `lists`.
fn answer_catch_up(e: &mut Engine, script: &Script, lists: Result<Reply, BackendError>, now: u64) {
    let sent = script.take_sent();
    let find = |is: fn(&Command) -> bool| {
        sent.iter()
            .find_map(|(id, c)| is(c).then_some(*id))
            .expect("the welcome's catch-up")
    };
    let resync = find(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchChannelDeltas { .. })
        )
    });
    let workspaces = find(|c| *c == Command::Directory(DirectoryCommand::FetchMyWorkspaces));
    let nothing = ChannelDeltas {
        channels: Vec::new(),
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(
        resync,
        answer(MessagingReply::Deltas(nothing)),
    ));
    script.say(Event::Reply(workspaces, lists));
    e.poll(at(now));
    script.take_sent();
}

/// A fetch that gave up for a while (it may work if tried again) leaves
/// its store showing the failure, which a replay doesn't repair: the next
/// welcome catches up in full, resumed or not; once.
#[test]
fn a_failed_fetch_is_repaired_by_the_next_welcome_even_resumed() {
    let (mut e, script) = opened();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    // The connection stopped under it: not one the policy retries, so
    // its answer.
    let stopped = Err(BackendError::Refused(Refusal::NotConnected));
    answer_catch_up(&mut e, &script, stopped, 2);
    drop_at(&mut e, &script, 3);
    back(&mut e, &script, SessionStart::Resumed, 4);
    assert_eq!(e.last_sync(), Some(SyncKind::Resynced));
    let (resyncs, others) = sent(&script);
    assert!(caught_up_again(&others), "{others:?}");
    assert_eq!(resyncs.len(), 1, "every channel, in one round trip");

    // Repaired once: the next resume is a resume.
    drop_at(&mut e, &script, 5);
    back(&mut e, &script, SessionStart::Resumed, 6);
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    let (resyncs, others) = sent(&script);
    assert!(resyncs.is_empty() && others.is_empty(), "{others:?}");
}

/// A fetch refused for good (not allowed, not found, invalid), an answer
/// not understood, or a code this build doesn't know would fail again on
/// every catch-up: it never makes a resumed welcome catch up, so the
/// welcomes after it are plain resumes.
#[test]
fn a_fetch_refused_for_good_leaves_the_next_welcomes_plain_resumes() {
    let (mut e, script) = opened();
    let api = |code: ServerCode| -> Result<Reply, BackendError> {
        Err(BackendError::Api(ApiError::new(code, "No.")))
    };
    let lasting = [
        (SessionStart::New, api(ErrorCode::Forbidden.into())),
        (SessionStart::Resync, Err(BackendError::NotUnderstood)),
        (SessionStart::Resync, api(ServerCode::Unknown(99))),
        (SessionStart::Resync, api(ServerCode::Unknown(0))),
    ];
    for ((start, failure), now) in lasting.into_iter().zip([10, 20, 30, 40]) {
        script.say(welcomed(start));
        e.poll(at(now));
        answer_catch_up(&mut e, &script, failure.clone(), now + 1);
        for blip in [now + 2, now + 4] {
            drop_at(&mut e, &script, blip);
            back(&mut e, &script, SessionStart::Resumed, blip + 1);
            assert_eq!(e.last_sync(), Some(SyncKind::Resumed), "{failure:?}");
            let (resyncs, others) = sent(&script);
            assert!(resyncs.is_empty() && others.is_empty(), "{others:?}");
        }
    }
}
