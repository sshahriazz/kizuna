//! K17's rows as things change, in headless windows (docs/04 §9.7, §10.3): the jump pill over
//! a virtual list ("2 new messages", back to the bottom, a Tab stop while shown, the first
//! unread pill at the top, its entrance and the same under reduce motion), and what each change
//! re-renders (a hover, the Inbox's dip, a badge's count and its arrival).

mod list_item_support;

use gpui::{Focusable as _, TestAppContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::list_item::Offer;
use kizuna_ui_kit::motion::icon::Moment;
use kizuna_ui_kit::motion::{Toward, choreography};
use list_item_support::counts::{self, FRAME_MS, frames_in, run};
use list_item_support::jump::{self, LIST, ROWS};
use list_item_support::tree::{node, snapshot};
use list_item_support::{activate, click, focused, press};

// The jump pill.

#[gpui::test]
fn the_jump_pill_says_how_many_new_messages_and_takes_you_back_down(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    assert_eq!(jump::offer(&view, cx), None, "at the bottom: no pill");
    assert_eq!(jump::pill(cx), None);

    jump::wheel(cx, 1500.0);
    jump::push(&view, cx, 2);
    assert_eq!(jump::offer(&view, cx), Some(Offer::New(2)));
    let tree = snapshot(cx);
    node(&tree, "Button", "2 new messages");

    // Centred, `space-4` above the list's bottom edge.
    let pill = jump::pill(cx).expect("the pill is drawn");
    let frame = jump::frame(cx);
    let s4 = f32::from(jump::space_4(cx));
    assert!(
        f32::from(pill.center().x - frame.center().x).abs() < 1.0,
        "centred"
    );
    assert!(
        (f32::from(frame.bottom() - pill.bottom()) - s4).abs() < 1.0,
        "space-4 above the bottom: {pill:?} in {frame:?}"
    );

    // Pressed: back to the newest message, and the pill goes.
    click(cx, "jump-pill");
    assert!(jump::at_bottom(&view, cx));
    assert!(jump::shows(cx, ROWS + 1), "the newest message shows");
    assert_eq!(jump::offer(&view, cx), None);
    jump::play(cx, 300);
    assert_eq!(jump::pill(cx), None, "gone");
}

#[gpui::test]
fn one_new_message_is_singular_and_far_up_the_pill_offers_the_present(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    jump::wheel(cx, 1500.0);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(jump::offer(&view, cx), Some(Offer::Present));
    node(&snapshot(cx), "Button", "Jump to present");
    jump::push(&view, cx, 1);
    assert_eq!(jump::offer(&view, cx), Some(Offer::New(1)));
    node(&snapshot(cx), "Button", "1 new message");
}

#[gpui::test]
fn the_pill_is_a_tab_stop_while_shown_and_hands_focus_to_the_list(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    jump::wheel(cx, 1500.0);
    jump::push(&view, cx, 2);
    jump::tab_to_list(cx);
    assert_eq!(
        press(cx, "tab"),
        "pill",
        "the pill is the stop after the list"
    );
    activate(cx, "enter");
    assert_eq!(
        focused(cx),
        LIST,
        "the pill goes, so focus goes to the list"
    );
    assert!(jump::at_bottom(&view, cx));
    jump::play(cx, 300);
    assert_eq!(press(cx, "tab"), "after", "no pill to stop at now");
}

#[gpui::test]
fn the_first_unread_pill_sits_at_the_top_and_asks_its_owner(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    assert_eq!(jump::top_pill(cx), None, "hidden until the owner says");
    jump::unread_above(&view, cx, true);
    node(&snapshot(cx), "Button", "Jump to first unread");
    let top = jump::top_pill(cx).expect("the top pill is drawn");
    let frame = jump::frame(cx);
    let s4 = f32::from(jump::space_4(cx));
    assert!(
        (f32::from(top.top() - frame.top()) - s4).abs() < 1.0,
        "space-4 under the top: {top:?} in {frame:?}"
    );
    click(cx, "jump-pill-top");
    assert_eq!(jump::asked(&view, cx), 1, "the owner goes there");
    assert!(jump::at_bottom(&view, cx), "the pill moves nothing itself");
}

/// G48: the top pill pressed from the keyboard asks its owner once and hands focus to the list
/// (the pill goes), so the place the owner lands on is what is heard next.
#[gpui::test]
fn the_first_unread_pill_from_the_keyboard_hands_focus_to_the_list(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    jump::unread_above(&view, cx, true);
    let top = view.read_with(cx, |m, cx| m.top.read(cx).focus_handle(cx));
    cx.update(|window, cx| window.focus(&top, cx));
    assert_eq!(focused(cx), "top pill");
    activate(cx, "enter");
    assert_eq!(jump::asked(&view, cx), 1, "the owner goes there");
    assert_eq!(focused(cx), LIST, "focus is on the list");
}

#[gpui::test]
fn the_pill_rises_into_place(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, true);
    let m = cx.update(|_, cx| cx.theme().motion);
    let travel = choreography::pill(&m, Toward::Up)
        .travel
        .expect("the pill travels")
        .distance;
    let travel = f32::from(travel);
    assert!(travel > 0.0);
    let drop = jump::first_drop(&view, cx);
    assert!(
        drop > travel * 0.5 && drop <= travel + 1.0,
        "first drawn {drop} px below its place (move-pill is {travel})"
    );
    jump::play(cx, 1000);
    let pill = jump::pill(cx).expect("still there");
    let rest = jump::frame(cx).bottom() - jump::space_4(cx);
    assert!(f32::from(pill.bottom() - rest).abs() < 1.0, "then in place");
}

#[gpui::test]
fn under_reduce_motion_the_pill_appears_in_place(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, true);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    cx.run_until_parked();
    let drop = jump::first_drop(&view, cx);
    assert!(drop.abs() < 1.0, "no movement, only a fade: {drop} px off");
}

// What a change re-renders.

#[gpui::test]
fn hovering_a_row_re_renders_its_cached_region_once_and_nothing_else(cx: &mut TestAppContext) {
    let (t, cx) = counts::open(cx, 2);
    let before = t.counts.now();
    counts::hover(cx, "design");
    let entered = t.counts.now();
    assert_eq!(
        entered.channels - before.channels,
        1,
        "the rows' view, once"
    );
    assert_eq!(
        entered.content, before.content,
        "the content beside it never"
    );
    run(cx, 30, 16);
    assert_eq!(t.counts.now(), entered, "and nothing after");
    counts::hover(cx, "random");
    let moved = t.counts.now();
    assert_eq!(moved.channels - entered.channels, 1, "row to row: once");
    assert_eq!(moved.content, before.content);
}

#[gpui::test]
fn the_inbox_dip_re_renders_its_leaf_and_thin_parents_never_the_cached_rows(
    cx: &mut TestAppContext,
) {
    let (t, cx) = counts::open(cx, 2);
    let m = cx.update(|_, cx| cx.theme().motion);
    let length = Moment::Inbox.length(&m);
    assert!(!length.is_zero());
    let before = t.counts.now();
    t.inbox.update(cx, |icon, cx| icon.landed(cx));
    cx.run_until_parked();
    run(cx, frames_in(length) + 20, FRAME_MS);
    let after = t.counts.now();
    let ticks = after.root - before.root;
    assert_eq!(
        after.region - before.region,
        ticks,
        "the region only with its leaf"
    );
    assert_eq!(after.channels, before.channels, "the cached rows never");
    assert_eq!(after.content, before.content, "the cached content never");
    assert!(ticks > 1, "it moves: {ticks} renders");
    assert!(
        ticks <= frames_in(length) + 3,
        "{ticks} renders over {length:?}: one a frame at most"
    );
    run(cx, 30, 16);
    assert_eq!(t.counts.now(), after, "then nothing");
}

#[gpui::test]
fn a_badge_count_cross_fades_in_its_region_only_while_it_fades(cx: &mut TestAppContext) {
    let (t, cx) = counts::open(cx, 2);
    let fade = cx.update(|_, cx| cx.theme().motion.duration.micro.enter);
    assert!(!fade.is_zero());
    let before = t.counts.now();
    t.channels.update(cx, |c, cx| {
        c.mentions = 3;
        cx.notify();
    });
    cx.run_until_parked();
    run(cx, frames_in(fade) + 20, FRAME_MS);
    let after = t.counts.now();
    let renders = after.channels - before.channels;
    assert!(renders > 1, "the numbers cross-fade: {renders} renders");
    assert!(
        renders <= frames_in(fade) + 3,
        "{renders} renders over {fade:?}: only while it fades"
    );
    assert_eq!(after.content, before.content, "the content beside it never");
    run(cx, 30, 16);
    assert_eq!(t.counts.now(), after, "then nothing");
}

#[gpui::test]
fn under_reduce_motion_a_badge_count_changes_in_one_render(cx: &mut TestAppContext) {
    let (t, cx) = counts::open(cx, 2);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    cx.run_until_parked();
    let before = t.counts.now();
    t.channels.update(cx, |c, cx| {
        c.mentions = 3;
        cx.notify();
    });
    cx.run_until_parked();
    run(cx, 30, 16);
    let after = t.counts.now();
    assert_eq!(after.channels - before.channels, 1, "at once");
    assert_eq!(after.content, before.content);
}

#[gpui::test]
fn a_badge_fades_in_when_it_appears(cx: &mut TestAppContext) {
    let (t, cx) = counts::open(cx, 0);
    let full = counts::badge_fill(cx).a;
    assert_eq!(counts::badge_alpha(cx), None, "no mentions, no badge");
    t.channels.update(cx, |c, cx| {
        c.mentions = 3;
        cx.notify();
    });
    cx.run_until_parked();
    let first = counts::badge_alpha(cx).unwrap_or(0.0);
    assert!(first < full - 0.05, "it starts faint: {first} of {full}");
    let fade = cx.update(|_, cx| cx.theme().motion.duration.micro.enter);
    run(cx, frames_in(fade) + 20, FRAME_MS);
    let settled = counts::badge_alpha(cx).expect("the badge is drawn");
    assert!(
        (settled - full).abs() < 0.01,
        "then whole: {settled} of {full}"
    );
}

#[gpui::test]
fn under_reduce_motion_a_badge_appears_at_once(cx: &mut TestAppContext) {
    let (t, cx) = counts::open(cx, 0);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    cx.run_until_parked();
    let full = counts::badge_fill(cx).a;
    t.channels.update(cx, |c, cx| {
        c.mentions = 3;
        cx.notify();
    });
    cx.run_until_parked();
    let first = counts::badge_alpha(cx).expect("drawn at once");
    assert!(
        (first - full).abs() < 0.01,
        "whole at once: {first} of {full}"
    );
}

#[gpui::test]
fn the_row_under_the_jump_pill_takes_no_hover(cx: &mut TestAppContext) {
    let (view, cx) = jump::open(cx, false);
    jump::wheel(cx, 1500.0);
    jump::push(&view, cx, 2);
    let pill = jump::pill(cx).expect("the pill is drawn");
    let list = view.read_with(cx, |m, _| m.list.clone());
    let frame = jump::frame(cx);
    // A row away from the pill takes the hover…
    let away = gpui::point(pill.center().x, frame.top() + gpui::px(60.));
    cx.simulate_mouse_move(away, None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(
        list.read_with(cx, |l, _| l.hovered()).is_some(),
        "a row is hovered"
    );
    // …the one under the pill doesn't, while the pointer is on the pill.
    for dx in [0., 2., 4.] {
        let on = gpui::point(pill.center().x + gpui::px(dx), pill.center().y);
        cx.simulate_mouse_move(on, None, gpui::Modifiers::none());
        cx.run_until_parked();
    }
    assert_eq!(
        list.read_with(cx, |l, _| l.hovered()),
        None,
        "the row under the pill took the hover"
    );
}
