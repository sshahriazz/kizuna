//! Alerts in a resume's replay (O1): kept in the replay, so a blip never
//! loses a DM's or a mention's notification; but held until the replay is
//! all in (`Event::Replayed`), however many polls it takes, then dropped
//! if their message was read meanwhile (on another device: its read state
//! is replayed too). A replay cut short (a drop, another welcome) lets
//! them go the same way; a sign-out forgets them.

use kizuna_client_core::backend::{Alert, AlertKind, ReadState, ReadStatePush};
use kizuna_client_engine::Notice;

use super::*;

/// Someone mentioned you in #general, at `seq`.
fn alerted(seq: u64) -> Event {
    Event::Pushed(Push::ReadState(ReadStatePush::Alert(Box::new(Alert {
        kind: AlertKind::Mention,
        workspace: None,
        channel: Some(ch("general")),
        message: Some(id("m")),
        seq,
        actor: Some(id("mei")),
        emoji: String::new(),
        text: "Over to you.".into(),
        unreadable: false,
        notification: None,
        created_at_ms: 0,
        summary: None,
        urgent: false,
    }))))
}

/// #general read up to `seq` (on another device).
fn read_up_to(seq: u64) -> Event {
    Event::Pushed(Push::ReadState(ReadStatePush::ReadStates(vec![
        ReadState {
            channel: ch("general"),
            workspace: None,
            last_read_seq: seq,
            last_read_message: None,
            mention_count: 0,
            last_mention_seq: 0,
        },
    ])))
}

/// The seqs of the alerts among `notices`, in order.
fn alerts(notices: &[Notice]) -> Vec<u64> {
    notices
        .iter()
        .filter_map(|n| match n {
            Notice::Alerted(alert) => Some(alert.seq),
            _ => None,
        })
        .collect()
}

/// Back after a blip: the welcome (resumed), then the replay begins.
fn resumed(e: &mut Engine, script: &Script, now: u64) {
    script.say(welcomed(SessionStart::Resumed));
    script.say(Event::Status(connected()));
    let update = e.poll(at(now));
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    assert!(alerts(&update.notices).is_empty());
}

#[test]
fn alerts_replayed_for_messages_read_meanwhile_are_dropped() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    // 5 and 6 mentioned you; on another device you read up to 5 after
    // its alert came.
    script.say(welcomed(SessionStart::Resumed));
    script.say(Event::Status(connected()));
    script.say(alerted(5));
    script.say(alerted(6));
    script.say(read_up_to(5));
    script.say(Event::Replayed);
    let update = e.poll(at(3));
    assert_eq!(e.last_sync(), Some(SyncKind::Resumed));
    assert_eq!(alerts(&update.notices), [6], "5 was read meanwhile");

    // Live again: an alert comes at once.
    script.say(alerted(7));
    assert_eq!(alerts(&e.poll(at(4)).notices), [7]);
}

/// The replay comes a frame at a time, so a poll may hold only part of
/// it: a read state in a later poll than its alert still cancels it.
#[test]
fn a_read_state_in_a_later_poll_still_cancels_its_alert() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    resumed(&mut e, &script, 3);
    script.say(alerted(5));
    assert!(alerts(&e.poll(at(4)).notices).is_empty(), "held");
    script.say(read_up_to(5));
    script.say(alerted(6));
    assert!(alerts(&e.poll(at(5)).notices).is_empty(), "held");
    script.say(Event::Replayed);
    assert_eq!(alerts(&e.poll(at(6)).notices), [6], "5 was read meanwhile");
}

/// The connection drops mid-replay (or another welcome comes first): what
/// was held goes then, read ones left out; none is lost or held for ever.
#[test]
fn a_replay_cut_short_lets_its_alerts_go() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    resumed(&mut e, &script, 3);
    script.say(alerted(5));
    script.say(alerted(6));
    script.say(read_up_to(5));
    assert!(alerts(&e.poll(at(4)).notices).is_empty(), "held");
    script.say(Event::Status(Status::Reconnecting {
        attempt: 1,
        retry_at: at(10),
    }));
    assert_eq!(alerts(&e.poll(at(5)).notices), [6], "5 was read meanwhile");

    // Resumed again, cut short by the next welcome this time.
    resumed(&mut e, &script, 11);
    script.say(alerted(7));
    assert!(alerts(&e.poll(at(12)).notices).is_empty(), "held");
    script.say(welcomed(SessionStart::Resync));
    assert_eq!(alerts(&e.poll(at(13)).notices), [7]);
    script.take_sent();
    script.say(alerted(8));
    assert_eq!(alerts(&e.poll(at(14)).notices), [8], "not resumed: live");
}

/// Signing out mid-replay forgets what was held.
#[test]
fn signing_out_forgets_held_alerts() {
    let (mut e, script) = caught_up();
    drop_at(&mut e, &script, 2);
    resumed(&mut e, &script, 3);
    script.say(alerted(5));
    assert!(alerts(&e.poll(at(4)).notices).is_empty(), "held");
    e.handle(Intent::SignOut, at(5));
    script.say(Event::Replayed);
    assert!(alerts(&e.poll(at(6)).notices).is_empty(), "forgotten");
}

/// Without a resume nothing is held: an alert comes with the poll that
/// heard it, read state or not.
#[test]
fn live_alerts_are_never_held() {
    let (mut e, script) = caught_up();
    script.say(alerted(5));
    script.say(read_up_to(5));
    assert_eq!(alerts(&e.poll(at(2)).notices), [5]);
}
