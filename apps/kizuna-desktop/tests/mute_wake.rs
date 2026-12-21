//! Timed mutes ending (docs/04 §9.5 "Channel row states"; G21, G22), headless: the sidebar's
//! row and the rail's tile are built for a minute, so a mute that ends inside a minute still
//! holds for that minute; they wake at the start of the next one and lose the muted look then,
//! and nothing draws in between (a wake at the end itself would rebuild for the same minute,
//! still muted, and wake again at once, every frame).

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{NotificationPref, NotificationPrefs, PrefScope, ReadStatePush};
use kizuna_client_view::channel::Calendar;
use kizuna_desktop::shell::names::{RAIL_VIEW, SIDEBAR_VIEW};
use kizuna_feature_messaging::Clock;
use kizuna_session::{Event, Push, RenderCounts};
use support::world::{id, shell_window};
use support::{NOW_MS, find, poke, snapshot};

/// #general's sidebar row says it is muted.
fn general_muted(cx: &mut VisualTestContext) -> bool {
    let tree = snapshot(cx);
    let row = find(&tree, "TreeItem", |l| l.starts_with("general")).expect("the row");
    row.label.as_deref().is_some_and(|l| l.contains("muted"))
}

/// The app's clock stands at `unix_ms` (the test clock doesn't move by itself).
fn clock_at(unix_ms: i64, cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_global(Clock::fixed(unix_ms, Calendar::default())));
}

#[gpui::test]
fn a_mute_ending_inside_a_minute_wakes_on_the_next_and_draws_nothing_in_between(
    cx: &mut TestAppContext,
) {
    let (_view, server, session, cx) = shell_window(cx);
    let minute = NOW_MS - NOW_MS.rem_euclid(60_000);
    let ends = minute + 90_000;
    let prefs = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id("general")),
            muted: true,
            muted_until_ms: ends,
        }],
        ..NotificationPrefs::default()
    };
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Prefs(prefs))));
    poke(&session, cx);
    assert!(general_muted(cx), "muted now");

    // The clock passes the mute's end, inside its minute: still muted, and no view draws.
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    clock_at(ends + 1_000, cx);
    let wait = u64::try_from(ends + 1_000 - NOW_MS).unwrap();
    cx.executor().advance_clock(Duration::from_millis(wait));
    cx.run_until_parked();
    let drawn = counts.since(&before);
    for view in [SIDEBAR_VIEW, RAIL_VIEW] {
        assert!(!drawn.contains_key(view), "{view} waits: {drawn:?}");
    }
    assert!(general_muted(cx), "the minute it ends in still holds it");

    // The next minute starts: unmuted.
    clock_at(minute + 120_000, cx);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert!(!general_muted(cx), "unmuted on the minute");
}
