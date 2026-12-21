//! A thread's motion in the right panel, headless, with real motion tokens (docs/04 §7.3
//! "Row", the gap audit's G51): someone's new reaction on a reply pops and plays in that reply
//! alone. The panel, the thread and its replies' screen are thin at rest, so the other replies,
//! the reply composer, the main pane and the rail are reused from their caches, and then
//! nothing asks for frames.

#![allow(clippy::unwrap_used)]

mod support;
mod threads_world;

use gpui::TestAppContext;
use kizuna_client_core::backend::ReactionChange;
use kizuna_desktop::shell::names::{HEADER_VIEW, RAIL_VIEW};
use kizuna_feature_composer::names::COMPOSER_VIEW;
use kizuna_feature_messaging::names::ROW_VIEW;
use kizuna_feature_threads::names::INBOX_VIEW;
use kizuna_session::{Event, Push, RenderCounts};
use support::motion::{frame, open, quiet, run};
use support::poke;
use support::world::{id, shell};
use threads_world::{mei, open_plan, people};

#[gpui::test]
fn a_reaction_on_a_reply_redraws_that_reply_alone(cx: &mut TestAppContext) {
    let (view, server, session, cx) = open(8, cx);
    people(&server, &session, cx);
    open_plan(&server, &session, cx);
    quiet(cx);
    let shell = shell(&view, cx);
    assert!(
        shell.read_with(cx, |s, _| s.thread_panel().is_some()),
        "the thread is open"
    );
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    frame(cx, 16);

    let before = counts.snapshot();
    let change = ReactionChange {
        channel: id("plan"),
        message: id("r2"),
        emoji: "🎉".into(),
        person: mei(),
        count: 1,
    };
    server.say(Event::Pushed(Push::ReactionAdded(change)));
    poke(&session, cx);
    let frames = run(cx, 600) as u64 + 2;
    let drawn = counts.since(&before);
    let rows = drawn.get(ROW_VIEW).copied().unwrap_or(0);
    assert!(frames > 5, "the pop and the play take frames: {frames}");
    // The reacted reply each frame; the push may lay the replies out once more.
    assert!(
        rows <= frames + 6,
        "only the reacted reply draws each frame: {drawn:?} over {frames} frames"
    );
    for once in [COMPOSER_VIEW, INBOX_VIEW] {
        assert!(drawn.get(once).is_none_or(|n| *n <= 1), "{once}: {drawn:?}");
    }
    for quiet_view in [HEADER_VIEW, RAIL_VIEW] {
        assert!(!drawn.contains_key(quiet_view), "{quiet_view}: {drawn:?}");
    }

    let before = counts.snapshot();
    frame(cx, 16);
    frame(cx, 500);
    assert!(
        counts.since(&before).is_empty(),
        "then nothing draws: {:?}",
        counts.since(&before)
    );
}
