//! The channel's motion (S6; docs/04 §7.3 rows 25–30, 51–56 and 61, §8.6, §8.8.3), headless,
//! with real motion tokens:
//!
//! - **Motion stays in the channel and ends.** A message coming in at the bottom fades in with
//!   the fresh tint, which then settles, within its tokens' frames; no row draws more than once a
//!   frame, only the moving row draws each frame (the views above the list are thin and
//!   uncached, G51), the header, rail and composer aren't drawn, and then nothing asks for frames.
//! - **Reduce motion**: the same message takes the reduced fade with no tint, so it is still
//!   well before the tint would have settled.
//! - **Your reaction** pops its chip and plays its emoji once; someone
//!   else's new chip plays its emoji once; a count going up plays nothing.
//! - **Your send**: the plane nudges once, in the composer's own leaf; "Sending…" waits
//!   `delay-pending` before it shows.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::ReactionChange;
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::names::{HEADER_VIEW, RAIL_VIEW};
use kizuna_feature_composer::names::COMPOSER_VIEW;
use kizuna_feature_messaging::names::{ROW_VIEW, SEND_NOTE};
use kizuna_session::{
    Command, Event, MessagingCommand, MessagingReply, Push, RenderCounts, Reply, Session,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::emoji::clock;
use support::motion::{frame, ms, on_screen, quiet, run, said, screen};
use support::world::{id, shell};
use support::{TestServer, poke};

/// #general on eight lines, counting renders.
fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    RenderCounts,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = support::motion::open(8, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    (view, server, session, counts, cx)
}

fn arrive(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let new = said("m9", 9, id("aiko"), "Shipping it.");
    server.say(Event::Pushed(Push::MessagePosted(Box::new(new), None)));
    poke(session, cx);
}

#[gpui::test]
fn a_message_coming_in_fades_and_settles_then_nothing_draws(cx: &mut TestAppContext) {
    let (view, server, session, counts, cx) = open(cx);
    let rows = on_screen(&view, cx).len() as u64;
    assert!(rows >= 8, "the history shows: {rows}");

    let before = counts.snapshot();
    arrive(&server, &session, cx);
    let settle = cx.update(|_, cx| {
        let m = cx.theme().motion;
        m.duration.arrive.enter + m.duration.settle.enter
    });
    let frames = run(cx, ms(settle)) as u64;
    let drawn = counts.since(&before);
    let row_draws = drawn.get(ROW_VIEW).copied().unwrap_or(0);
    assert!(frames > 5, "the fade and the tint take frames: {frames}");
    let longest = ms(settle) / 16 + 8;
    assert!(
        frames <= longest,
        "the motion ends with its tokens: {frames} frames"
    );
    // Only the moving row draws each frame: the views between it and the window are thin and
    // uncached, so GPUI keeps every other row's cached frame (G51). The push itself may lay the
    // rows out once.
    assert!(
        row_draws <= frames + rows + 4,
        "only the moving row draws each frame: {drawn:?} over {frames} frames"
    );
    for quiet in [HEADER_VIEW, RAIL_VIEW, COMPOSER_VIEW] {
        assert!(!drawn.contains_key(quiet), "{quiet} drew: {drawn:?}");
    }
    // The status bar draws once, for the push ("Syncing…"), not for the motion.
    assert!(drawn.get("status-bar").is_none_or(|n| *n <= 1), "{drawn:?}");

    let before = counts.snapshot();
    frame(cx, 16);
    frame(cx, 500);
    assert!(
        counts.since(&before).is_empty(),
        "then nothing draws: {:?}",
        counts.since(&before)
    );
}

#[gpui::test]
fn under_reduce_motion_a_message_comes_in_with_no_tint(cx: &mut TestAppContext) {
    let (_view, server, session, counts, cx) = open(cx);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    quiet(cx);
    let (reduced, settle) = cx.update(|_, cx| {
        let m = cx.theme().motion;
        (m.duration.reduced.enter, m.duration.settle.enter)
    });
    assert!(settle > reduced, "the tint would outlast the reduced fade");
    arrive(&server, &session, cx);
    for _ in 0..ms(reduced) / 16 + 2 {
        frame(cx, 16);
    }
    let before = counts.snapshot();
    frame(cx, 16);
    frame(cx, 16);
    assert!(
        !counts.since(&before).contains_key(ROW_VIEW),
        "no tint settles under reduce motion: {:?}",
        counts.since(&before)
    );
}

#[gpui::test]
fn your_reaction_pops_and_plays_once_and_someone_elses_new_chip_plays(cx: &mut TestAppContext) {
    let (view, server, session, counts, cx) = open(cx);
    let screen = screen(&view, cx);
    let playing = |cx: &mut VisualTestContext| cx.update(|window, cx| clock::playing(window, cx));
    assert_eq!(playing(cx), 0, "at rest");

    // Yours: Aiko's 👍 on the last message turns yours.
    let before = counts.snapshot();
    screen.update(cx, |s, cx| s.add_reaction(id("m8"), "👍", cx));
    cx.run_until_parked();
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::AddReaction { .. })))
        .expect("your reaction went to the server");
    let reacted = MessagingReply::Reacted {
        changed: true,
        seq: 9,
        count: 2,
    };
    server.say(Event::Reply(asked, Ok(Reply::Messaging(reacted))));
    poke(&session, cx);
    frame(cx, 16);
    frame(cx, 16);
    assert_eq!(playing(cx), 1, "your reaction's emoji plays once");
    let frames = run(cx, 600) as u64 + 2;
    let drawn = counts.since(&before);
    let rows = on_screen(&view, cx).len() as u64;
    let row_draws = drawn.get(ROW_VIEW).copied().unwrap_or(0);
    // Only the reacted row draws each frame (G51); the reply may lay the rows out once more.
    assert!(
        row_draws <= frames + 2 * (rows + 2),
        "the pop, the burst and the play: {drawn:?} over {frames} frames"
    );
    assert!(drawn.get("status-bar").is_none_or(|n| *n <= 1), "{drawn:?}");
    assert!(!drawn.contains_key(COMPOSER_VIEW), "{drawn:?}");
    assert_eq!(playing(cx), 0, "played once, then at rest");

    // Someone else's new chip plays once.
    let change = ReactionChange {
        channel: id("general"),
        message: id("m7"),
        emoji: "🎉".into(),
        person: id("mateo"),
        count: 1,
    };
    server.say(Event::Pushed(Push::ReactionAdded(change)));
    poke(&session, cx);
    frame(cx, 16);
    frame(cx, 16);
    assert_eq!(playing(cx), 1, "a new chip of someone else's plays once");
    run(cx, 600);
    assert_eq!(playing(cx), 0);

    // A count going up on a chip already there plays nothing.
    let change = ReactionChange {
        channel: id("general"),
        message: id("m7"),
        emoji: "🎉".into(),
        person: id("aiko"),
        count: 2,
    };
    server.say(Event::Pushed(Push::ReactionAdded(change)));
    poke(&session, cx);
    frame(cx, 16);
    frame(cx, 16);
    assert_eq!(playing(cx), 0, "a count going up plays nothing");
    quiet(cx);
}

#[gpui::test]
fn your_send_nudges_the_plane_and_sending_waits_before_it_shows(cx: &mut TestAppContext) {
    let (view, _server, _session, counts, cx) = open(cx);
    let shell = shell(&view, cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input("Shipping it");
    quiet(cx);

    let before = counts.snapshot();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let plays = composer.read_with(cx, |c, cx| c.send_icon().read(cx).player().plays());
    assert_eq!(plays, 1, "the plane nudges once");
    let pending = cx.update(|_, cx| cx.theme().motion.delay.pending);
    frame(cx, 16);
    assert!(
        cx.debug_bounds(SEND_NOTE).is_none(),
        "\"Sending…\" waits {pending:?}"
    );
    frame(cx, ms(pending));
    frame(cx, 16);
    assert!(cx.debug_bounds(SEND_NOTE).is_some(), "then it shows");
    quiet(cx);
    let drawn = counts.since(&before);
    // The composer: emptied, and the plane's leaf; the status bar once, for the send itself.
    assert!(drawn.contains_key(COMPOSER_VIEW), "{drawn:?}");
    assert!(drawn.get("status-bar").is_none_or(|n| *n <= 1), "{drawn:?}");
}
