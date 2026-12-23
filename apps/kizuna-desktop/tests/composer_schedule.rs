//! Sending later from the composer's "Add" menu (G87), headless: in an hour, tomorrow morning,
//! or at a day and time chosen; the words stay in the field until the server has them, Enter
//! doesn't send them twice meanwhile, and one it refuses (or that the connection lost) keeps
//! them and says why; what can't be scheduled says so in the menu.

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;

use composer_world::{Desk, open, place};
use gpui::{TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::body::Span;
use kizuna_client_core::backend::{
    ApiError, ErrorCode, Refusal, ScheduledMessage, ScheduledStatus,
};
use kizuna_client_view::composer::words;
use kizuna_session::{Command, Event, MessagingCommand, MessagingReply};
use support::admin::{outline, press};
use support::world::id;
use support::{NOW_MS, activate, baseline, find, snapshot};

const HOUR: i64 = 3_600_000;

fn is_schedule(c: &Command) -> bool {
    matches!(
        c,
        Command::Messaging(MessagingCommand::ScheduleMessage { .. })
    )
}

/// When each message scheduled goes.
fn times(desk: &Desk) -> Vec<i64> {
    let at = |c| match c {
        Command::Messaging(MessagingCommand::ScheduleMessage { send_at_ms, .. }) => send_at_ms,
        _ => 0,
    };
    desk.commands(is_schedule).into_iter().map(at).collect()
}

/// The "Add" menu's Schedule list, open from the keyboard.
fn open_later(cx: &mut VisualTestContext) {
    press(words::ADD, cx);
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
}

/// The server has the message, going at `at`.
fn taken(desk: &Desk, at: i64, cx: &mut VisualTestContext) {
    let kept = ScheduledMessage {
        id: id("later"),
        channel: id("general"),
        text: Some("stand up".into()),
        send_at_ms: at,
        created_at_ms: NOW_MS,
        status: ScheduledStatus::Scheduled,
        message: None,
        failure: String::new(),
    };
    desk.answer(is_schedule, MessagingReply::Scheduled(kept), cx);
}

#[gpui::test]
fn in_an_hour_by_keys_and_the_field_empties_once_the_server_has_it(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand up");
    open_later(cx);
    baseline::check("composer-add-menu", &outline(cx));
    activate(cx, "enter");
    assert_eq!(times(&desk), [NOW_MS + HOUR]);
    assert_eq!(desk.words(cx), "stand up", "until the server has it");
    assert!(desk.reads(words::SCHEDULING, cx));
    // Enter now doesn't send it as well.
    desk.focus(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(desk.sends().is_empty());

    taken(&desk, NOW_MS + HOUR, cx);
    assert_eq!(desk.words(cx), "");
    // On the line over the frame (it is announced as well).
    let line = |cx: &mut VisualTestContext| {
        find(&snapshot(cx), "Label", |l| l.starts_with("Scheduled for ")).is_some()
    };
    assert!(line(cx), "{}", outline(cx));
    cx.simulate_input("n");
    cx.run_until_parked();
    assert!(!line(cx), "until the next key");
}

#[gpui::test]
fn its_formatting_and_what_was_typed_meanwhile_are_kept(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand ");
    cx.simulate_keystrokes("secondary-b");
    cx.simulate_input("up");
    open_later(cx);
    activate(cx, "enter");
    let scheduled = desk.commands(is_schedule);
    let [Command::Messaging(MessagingCommand::ScheduleMessage { formatted, .. })] = &scheduled[..]
    else {
        panic!("one: {scheduled:?}")
    };
    let bold = |s: &Span| matches!(s, Span::Text { text, marks } if text == "up" && marks.bold);
    let formatted = formatted.as_ref().expect("its formatting");
    assert!(formatted.lines[0].spans.iter().any(bold), "{formatted:?}");
    desk.focus(cx);
    cx.simulate_input(" now");
    taken(&desk, NOW_MS + HOUR, cx);
    assert_eq!(desk.words(cx), "stand up now", "a message of its own");
}

#[gpui::test]
fn one_refused_or_lost_keeps_the_words_and_says_why(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand up");
    let no = ApiError::new(ErrorCode::Forbidden, "You can't schedule more messages.");
    let lost = Refusal::NotConnected;
    let said = [no.message.clone(), lost.message().to_owned()];
    for (error, said) in [no.into(), lost.into()].into_iter().zip(said) {
        open_later(cx);
        activate(cx, "enter");
        let asked = desk.server.sent(is_schedule).unwrap();
        desk.say(Event::Reply(asked, Err(error)), cx);
        assert_eq!(desk.words(cx), "stand up");
        assert!(desk.reads(&said, cx), "{}", outline(cx));
        assert!(!desk.reads(words::SCHEDULING, cx));
    }
    assert_eq!(times(&desk).len(), 2, "and it can go again");
}

#[gpui::test]
fn a_time_is_chosen_in_a_dialog(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand up");
    open_later(cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    let tree = snapshot(cx);
    let all = tree.root.outline();
    assert!(
        find(&tree, "Dialog", |l| l == words::SCHEDULE_TITLE).is_some(),
        "{all}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("composer-schedule", &all);
    // In the smallest window the date still has room for all of it, over the time.
    cx.simulate_resize(size(px(360.0), px(480.0)));
    cx.run_until_parked();
    let date = place("field:Date", cx);
    assert!(date.size.width > px(360.0 * 0.6), "{date:?}");
    // Tomorrow at 09:00 to begin with.
    press(words::SCHEDULE_CONFIRM, cx);
    let day = 24 * HOUR;
    let tomorrow = (NOW_MS / day + 1) * day + 9 * HOUR;
    assert_eq!(times(&desk), [tomorrow]);
    assert!(
        find(&snapshot(cx), "Dialog", |_| true).is_none(),
        "it closed"
    );
}

#[gpui::test]
fn cancel_schedules_nothing_and_gives_the_keys_back(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand up");
    open_later(cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    press(words::CANCEL, cx);
    assert!(times(&desk).is_empty());
    assert_eq!(desk.words(cx), "stand up");
    assert!(find(&snapshot(cx), "Dialog", |_| true).is_none());
}

#[gpui::test]
fn what_cant_be_scheduled_says_why_in_the_menu(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let why = |cx: &mut VisualTestContext| {
        press(words::ADD, cx);
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        json
    };
    assert!(why(cx).contains(words::SCHEDULE_EMPTY));
    desk.focus(cx);
    cx.simulate_input("stand up");
    desk.composer
        .update_in(cx, |c, window, cx| c.reply_to(id("m1"), window, cx));
    assert!(why(cx).contains(words::SCHEDULE_REPLY));
    desk.focus(cx);
    cx.simulate_keystrokes("escape");
    desk.offline(cx);
    assert!(why(cx).contains(words::SCHEDULE_OFFLINE));
}

#[gpui::test]
fn the_dialog_left_open_never_schedules_another_channels_words(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("stand up");
    open_later(cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    // A notification opens another channel behind it.
    desk.go("design", cx);
    press(words::SCHEDULE_CONFIRM, cx);
    assert!(times(&desk).is_empty());
}
