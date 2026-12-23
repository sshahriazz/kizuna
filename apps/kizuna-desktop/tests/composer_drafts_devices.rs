//! One draft written on two devices, headless: the newest change wins on every connection, not
//! only at launch. After a send, a draft begun on another device is never cleared by this one; a
//! draft typed (or sent) offline is compared with the server's before anything goes; and two
//! composers of one app never put older words over newer ones. What is typed is on this device
//! within a second, however long the typing goes on.

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;

use std::time::Duration;

use composer_world::drafts::{
    asks, clears, clock, emptied, emptied_elsewhere, is_ask, kept, pushed, reconnect, saved, saves,
    servers, written,
};
use composer_world::{Desk, open};
use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_view::composer::draft;
use kizuna_session::{ChannelId, Command, CommandId, Event, Intent, MessagingCommand, Reply};
use support::world::id;
use support::{NOW_MS, wait};

const MINUTE: i64 = 60_000;

/// #general open, and the server has said it holds no draft of it.
fn undrafted(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let (desk, cx) = open(cx);
    desk.answer(is_ask, servers(None, 0, 0), cx);
    (desk, cx)
}

/// `words` typed in #general, and the server has them as number `seq`.
fn typed_and_saved(desk: &Desk, words: &str, seq: u64, cx: &mut VisualTestContext) {
    cx.simulate_input(words);
    wait(Duration::from_secs(2), cx);
    saved(desk, seq, cx);
}

/// Another composer of the app keeps `words` as `channel`'s draft, typed `at_ms`.
fn kept_elsewhere(desk: &Desk, channel: &str, words: &str, at_ms: i64, cx: &mut VisualTestContext) {
    let draft = kizuna_client_engine::KeptDraft {
        bytes: draft::pack(&written(words, None)).unwrap(),
        after_seq: 0,
        after_clear: true,
        written_at_ms: at_ms,
    };
    let keep: Intent = draft::keep(id(channel), Some(draft));
    desk.session.update(cx, |s, cx| s.handle(keep, cx));
    cx.run_until_parked();
}

/// The questions for `channel`'s draft.
fn asked_of(desk: &Desk, channel: &str) -> Vec<CommandId> {
    let of: ChannelId = id(channel);
    desk.server.all_sent(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchDraft { channel, .. }) if *channel == of)
    })
}

/// The server holds nothing where `ask` asked.
fn nothing_there(desk: &Desk, ask: CommandId, cx: &mut VisualTestContext) {
    let nothing = Reply::Messaging(servers(None, 0, 0));
    desk.say(Event::Reply(ask, Ok(nothing)), cx);
}

#[gpui::test]
fn a_draft_begun_on_another_device_after_a_send_is_never_cleared(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    typed_and_saved(&desk, "hello", 1, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(clears(&desk), 1, "the send emptied it everywhere");
    // The number the draft had: clearing makes no new one.
    saved(&desk, 1, cx);
    assert_eq!(kept(&desk, "general", cx), None, "nor is an empty one kept");

    pushed(&desk, "from my phone", 2, cx);
    assert_eq!(desk.words(cx), "from my phone");
    for _ in 0..2 {
        reconnect(&desk, cx);
        wait(Duration::from_secs(2), cx);
    }
    assert_eq!(clears(&desk), 1, "no other clearing went");
    assert_eq!(desk.words(cx), "from my phone");
}

#[gpui::test]
fn emptied_on_another_device_the_field_empties(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    typed_and_saved(&desk, "hello", 1, cx);
    emptied_elsewhere(&desk, 1, cx);
    assert_eq!(desk.words(cx), "");
    assert_eq!(clears(&desk), 0);
}

/// What another device wrote while a save of this one was on its way comes in as that is
/// answered.
#[gpui::test]
fn written_elsewhere_as_a_send_empties_the_draft_it_shows_once_that_is_done(
    cx: &mut TestAppContext,
) {
    let (desk, cx) = undrafted(cx);
    typed_and_saved(&desk, "hello", 1, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    pushed(&desk, "from my phone", 2, cx);
    assert_eq!(desk.words(cx), "", "the clearing is on its way");
    saved(&desk, 1, cx);
    assert_eq!(desk.words(cx), "from my phone");
}

#[gpui::test]
fn typed_offline_the_newest_change_wins_as_the_connection_is_back(cx: &mut TestAppContext) {
    for (phone_at, shown) in [
        (NOW_MS + MINUTE, "from my phone"),
        (NOW_MS - MINUTE, "half a thought"),
    ] {
        let mut app = cx.new_app();
        let (desk, cx) = undrafted(&mut app);
        desk.offline(cx);
        cx.simulate_input("half a thought");
        wait(Duration::from_secs(2), cx);
        reconnect(&desk, cx);
        assert!(saves(&desk).is_empty(), "asked what it has first");
        let phone = written("from my phone", None);
        desk.answer(is_ask, servers(Some(&phone), 1, phone_at), cx);
        assert_eq!(desk.words(cx), shown);
        assert_eq!(saves(&desk).len(), usize::from(shown == "half a thought"));
    }
}

#[gpui::test]
fn sent_offline_a_newer_draft_from_another_device_stays(cx: &mut TestAppContext) {
    for (phone_at, cleared) in [(NOW_MS + MINUTE, 0), (NOW_MS - MINUTE, 1)] {
        let mut app = cx.new_app();
        let (desk, cx) = undrafted(&mut app);
        typed_and_saved(&desk, "hello", 1, cx);
        desk.offline(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        reconnect(&desk, cx);
        assert_eq!(clears(&desk), 0, "asked what it has first");
        let phone = written("from my phone", None);
        desk.answer(is_ask, servers(Some(&phone), 2, phone_at), cx);
        assert_eq!(clears(&desk), cleared);
        let shown = if cleared == 0 { "from my phone" } else { "" };
        assert_eq!(desk.words(cx), shown);
    }
}

#[gpui::test]
fn emptied_on_another_device_the_words_kept_here_go_too(cx: &mut TestAppContext) {
    for (phone_at, shown) in [(NOW_MS + MINUTE, ""), (NOW_MS - MINUTE, "hello there")] {
        let mut app = cx.new_app();
        let (desk, cx) = undrafted(&mut app);
        typed_and_saved(&desk, "hello", 1, cx);
        desk.offline(cx);
        cx.simulate_input(" there");
        wait(Duration::from_secs(2), cx);
        reconnect(&desk, cx);
        // Emptied there: the number stays the one it had.
        desk.answer(is_ask, emptied(1, phone_at), cx);
        assert_eq!(desk.words(cx), shown);
    }
}

#[gpui::test]
fn a_save_whose_answer_was_lost_isnt_taken_for_another_devices(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    cx.simulate_input("keep");
    wait(Duration::from_secs(2), cx);
    assert_eq!(saves(&desk).len(), 1);
    // It reached the server, whose clock is ahead; the answer didn't come back.
    cx.simulate_input(" me");
    reconnect(&desk, cx);
    let first = written("keep", None);
    desk.answer(is_ask, servers(Some(&first), 1, NOW_MS + MINUTE), cx);
    assert_eq!(desk.words(cx), "keep me");
    assert!(saves(&desk).last().unwrap().same(&written("keep me", None)));
}

#[gpui::test]
fn three_minutes_of_typing_with_no_pause_are_on_this_device_all_along(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    const KEY: Duration = Duration::from_millis(300);
    for n in 1..=600_usize {
        cx.simulate_input("x");
        wait(KEY, cx);
        let here = kept(&desk, "general", cx).map_or(0, |words| words.len());
        // What was typed a second ago and before.
        assert!(here + 4 >= n, "{here} of {n} kept");
    }
    assert!(saves(&desk).is_empty(), "the server waits for a pause");
    wait(Duration::from_secs(1), cx);
    assert_eq!(saves(&desk).len(), 1);
}

#[gpui::test]
fn the_main_composer_never_puts_older_words_over_a_threads(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    desk.go("design", cx);
    desk.focus(cx);
    desk.offline(cx);
    cx.simulate_input("older");
    desk.go("general", cx);
    assert_eq!(kept(&desk, "design", cx).as_deref(), Some("older"));
    // The same conversation beside it, typed in later.
    kept_elsewhere(&desk, "design", "newer", NOW_MS + 5_000, cx);
    reconnect(&desk, cx);
    for ask in asked_of(&desk, "design") {
        nothing_there(&desk, ask, cx);
    }
    let sent = saves(&desk);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].same(&written("newer", None)));
    desk.go("design", cx);
    assert_eq!(desk.words(cx), "newer", "its own copy went");
}

#[gpui::test]
fn a_draft_already_seen_to_goes_again_if_it_was_written_since(cx: &mut TestAppContext) {
    let (desk, cx) = undrafted(cx);
    // The main composer sends the thread's draft kept from before.
    kept_elsewhere(&desk, "plan", "first", NOW_MS, cx);
    reconnect(&desk, cx);
    nothing_there(&desk, asked_of(&desk, "plan")[0], cx);
    saved(&desk, 1, cx);
    assert_eq!(kept(&desk, "plan", cx), None);
    // Written again beside it, then the connection drops before it goes.
    clock(5_000, cx);
    kept_elsewhere(&desk, "plan", "second", NOW_MS + 5_000, cx);
    reconnect(&desk, cx);
    let asked = asked_of(&desk, "plan");
    assert_eq!(asked.len(), 2, "asked again, one question each time");
    nothing_there(&desk, asked[1], cx);
    assert!(saves(&desk).last().unwrap().same(&written("second", None)));
    assert!(asks(&desk) < 8, "and nothing asked over and over");
}
