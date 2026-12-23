//! The composer's keys, modes and states, headless: a refusal said over the frame, slow mode's
//! countdown (on the line, in the field's description, and holding Enter), Esc leaving a reply
//! (G114); ↑ while your newest message is still on its way (G96); the field's height within its
//! pane (G94); focus as the composer goes and F6 where you may only read (G95); the emoji
//! picker over its button (G93); what an edit may empty and keep (G99).

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;

use std::time::Duration;

use composer_world::{
    Desk, ada, file, is_begin, is_edit, is_send, messages, open, open_with, place, said,
};
use gpui::{TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::body::{Mention, Span};
use kizuna_client_core::backend::{
    ApiError, Body, ErrorCode, Formatted, FormattedLine, MessageKind,
};
use kizuna_client_view::composer::{Mode, words};
use kizuna_desktop::shell::names::{COMPOSER, MAIN};
use kizuna_session::{Command, Event, MessageId, MessagingCommand, MessagingReply};
use support::world::{id, region};
use support::{NOW_MS, find, snapshot, wait};

/// The field's accessible description.
fn description(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    let hint = |c: &kizuna_feature_composer::ComposerView, cx: &gpui::App| {
        c.editor().read(cx).hint_text().map(ToString::to_string)
    };
    desk.composer.read_with(cx, hint)
}

/// You send `words`, and the server takes it, the next allowed in `seconds`.
fn sent_slowly(desk: &Desk, words: &str, seconds: i64, cx: &mut VisualTestContext) {
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let taken = MessagingReply::MessageSent {
        id: id("m3"),
        seq: 3,
        created_at_ms: NOW_MS,
        channel: id("general"),
        next_post_at_ms: Some(NOW_MS + seconds * 1_000),
    };
    desk.answer(is_send, taken, cx);
}

#[gpui::test]
fn slow_mode_counts_down_on_the_line_and_in_the_field_and_holds_enter(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    desk.general(|c| c.slowmode_seconds = 12, cx);
    assert_eq!(description(&desk, cx), None);
    sent_slowly(&desk, "one", 12, cx);
    assert_eq!(description(&desk, cx), Some(words::slow_spoken(12)));
    let field = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| window.debug_a11y_tree_json())
            .unwrap()
    };
    cx.simulate_accessibility_activation();
    assert!(
        field(cx).contains(&words::slow_spoken(12)),
        "read with the field"
    );

    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 1, "held, not sent");
    assert!(desk.reads(&words::slow_spoken(12), cx), "and it says why");
    assert_eq!(desk.words(cx), "two", "the words stay");

    for _ in 0..4 {
        wait(Duration::from_millis(250), cx);
    }
    let left = desk
        .composer
        .read_with(cx, |c, _| c.model().unwrap().slow_seconds());
    assert_eq!(left, 11);
    assert_eq!(description(&desk, cx), Some(words::slow_spoken(11)));
    for _ in 0..48 {
        wait(Duration::from_millis(250), cx);
    }
    assert_eq!(description(&desk, cx), None, "it ended");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 2);
}

#[gpui::test]
fn a_message_too_long_is_refused_over_the_frame_and_stays(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let long = "a".repeat(20_000);
    desk.composer.update(cx, |c, cx| {
        let editor = c.editor().clone();
        editor.update(cx, |e, cx| e.update_editor(cx, |e| e.insert_text(&long)));
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(desk.sends().is_empty(), "nothing went");
    let tree = snapshot(cx);
    let refused =
        find(&tree, "Alert", |_| true).or_else(|| find(&tree, "Status", |l| l.contains("long")));
    assert!(refused.is_some(), "{}", tree.root.outline());
    assert_eq!(desk.words(cx).len(), long.len(), "the words stay");
}

#[gpui::test]
fn esc_leaves_a_reply_and_keeps_what_was_written(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let asked: MessageId = id("m1");
    desk.composer
        .update_in(cx, |c, window, cx| c.reply_to(asked, window, cx));
    cx.simulate_input("yes");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(desk.mode(cx), Mode::Write);
    assert!(desk.focused(cx) && desk.words(cx) == "yes");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = desk.sends();
    let [Command::Messaging(MessagingCommand::SendMessage { options, .. })] = &sent[..] else {
        panic!("one message: {sent:?}")
    };
    assert_eq!(options.reply_to, None);
}

#[gpui::test]
fn replying_to_a_message_that_just_went_says_so(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    desk.composer
        .update_in(cx, |c, window, cx| c.reply_to(id("gone"), window, cx));
    cx.run_until_parked();
    assert_eq!(desk.mode(cx), Mode::Write);
    assert!(desk.reads(words::CANNOT_REPLY, cx));
}

#[gpui::test]
fn up_never_skips_a_message_still_on_its_way(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("just now");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(desk.mode(cx), Mode::Write, "not the older one");
    assert!(desk.reads(words::STILL_SENDING, cx));

    // Refused by the server: its Retry and Delete are in the list.
    let no = ApiError::new(ErrorCode::Forbidden, "You can't post here.");
    let send = desk.server.sent(is_send).unwrap();
    desk.say(Event::Reply(send, Err(no.into())), cx);
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert!(desk.reads(words::NOT_SENT, cx));

    // Sent after it: that is the newest, and can be edited.
    cx.simulate_input("again");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let taken = MessagingReply::MessageSent {
        id: id("m3"),
        seq: 3,
        created_at_ms: NOW_MS + 1,
        channel: id("general"),
        next_post_at_ms: None,
    };
    desk.answer(is_send, taken, cx);
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(desk.mode(cx), Mode::Edit(id("m3")));
}

#[gpui::test]
fn the_field_grows_to_a_share_of_its_pane(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    for _ in 0..80 {
        cx.simulate_keystrokes("shift-enter");
    }
    wait(Duration::from_millis(50), cx);
    let share = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        place("text-editor-frame", cx).size.height / place(MAIN, cx).size.height
    };
    let tall = share(cx);
    cx.simulate_resize(size(px(1600.0), px(860.0)));
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    let short = share(cx);
    assert!(
        (tall - short).abs() < 0.01,
        "{tall} then {short} of the pane"
    );
    assert!(tall <= 0.51, "{tall}: the pane's, less than the window's");
}

#[gpui::test]
fn focus_stays_as_the_channel_becomes_read_only_and_f6_rests_there(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    assert!(desk.focused(cx));
    desk.general(|c| c.can_post = false, cx);
    wait(Duration::from_millis(50), cx);
    let on = region(&desk.shell, cx);
    assert!(
        on == Some(COMPOSER) || on == Some(MAIN),
        "never nowhere: {on:?}"
    );
    // Around the window once: the composer is one of the stops, and it holds.
    let mut stops = Vec::new();
    for _ in 0..6 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
        stops.push(region(&desk.shell, cx));
    }
    assert!(stops.contains(&Some(COMPOSER)), "{stops:?}");
    while region(&desk.shell, cx) != Some(COMPOSER) {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    let tree = snapshot(cx);
    let strip = find(&tree, "Form", |l| l == words::COMPOSER).unwrap();
    assert!(strip.focused, "{}", tree.root.outline());
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    assert!(json.contains("You can read #general but not post."));
}

#[gpui::test]
fn the_emoji_picker_opens_over_its_button(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let smile = place("composer-emoji", cx);
    cx.simulate_click(smile.center(), gpui::Modifiers::none());
    wait(Duration::from_secs(1), cx);
    let cell = place("emoji-cell-0", cx);
    assert!(cell.bottom() <= smile.top(), "over it: {cell:?} {smile:?}");
    // At the button, not at the frame's start.
    let frame = place("composer-mention", cx);
    assert!(cell.left() > frame.left(), "{cell:?} {frame:?}");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let on = |cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        find(&tree, "Button", |l| l == words::EMOJI).is_some_and(|b| b.focused)
    };
    assert!(on(cx), "Esc gives the keys back to the button");
    // A pick: in at the caret, and the field has the keys.
    support::activate(cx, "enter");
    wait(Duration::from_secs(1), cx);
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert!(desk.focused(cx));
    assert!(!desk.words(cx).is_empty());
}

/// Your message `m2` as `lines`, with a file or not.
fn mine(lines: Vec<Span>, with_file: bool) -> Vec<kizuna_session::ChatMessage> {
    let mut all = messages();
    let mut m2 = said("m2", 2, ada(), "");
    let formatted = Formatted {
        lines: vec![FormattedLine::paragraph(lines)],
    };
    m2.kind = MessageKind::Text(formatted.body());
    if with_file {
        m2.attachments = vec![file("plan.pdf")];
    }
    all.pop();
    all.push(m2);
    all
}

fn plain(text: &str) -> Span {
    Span::Text {
        text: text.into(),
        marks: Default::default(),
    }
}

#[gpui::test]
fn an_edit_may_empty_the_words_of_a_message_with_files_only(cx: &mut TestAppContext) {
    let (desk, cx) = open_with(mine(vec![plain("the plan")], true), cx);
    cx.simulate_keystrokes("up secondary-a backspace");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == words::SAVE)
            .unwrap()
            .focusable
    );
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let edits = desk.commands(is_edit);
    let [Command::Messaging(MessagingCommand::EditMessage { text, .. })] = &edits[..] else {
        panic!("one edit: {edits:?}")
    };
    assert_eq!(text, "");
    assert_eq!(desk.mode(cx), Mode::Write);
}

#[gpui::test]
fn a_message_of_words_alone_cant_be_emptied(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_keystrokes("up secondary-a backspace enter");
    cx.run_until_parked();
    assert!(desk.commands(is_edit).is_empty());
    assert_eq!(desk.mode(cx), Mode::Edit(id("m2")), "still editing");
}

#[gpui::test]
fn an_edit_keeps_every_mention_the_message_had(cx: &mut TestAppContext) {
    let mentions = [
        Mention::Role(id("Designers")),
        Mention::Here,
        Mention::Everyone,
        Mention::Channel(id("elsewhere")),
    ];
    let spans = mentions.map(Span::Mention).to_vec();
    let (desk, cx) = open_with(mine(spans, false), cx);
    cx.simulate_keystrokes("up");
    cx.simulate_input(" look");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let edits = desk.commands(is_edit);
    let [Command::Messaging(MessagingCommand::EditMessage { text, .. })] = &edits[..] else {
        panic!("one edit: {edits:?}")
    };
    let body = Body::plain(text);
    let named: Vec<Mention> = body.form().mentions().copied().collect();
    assert_eq!(named, mentions, "{text}");
    assert!(desk.commands(is_begin).is_empty());
}
