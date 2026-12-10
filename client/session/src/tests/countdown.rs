//! "Slow down" through a view model: the countdown's arguments carry the
//! time ([`Feed::new_timed`]), so the watch's tick each shown second
//! rebuilds it, and its region redraws once a shown second until the
//! countdown ends, then never again.
//!
//! **What this test assumes of the mock and the engine** (check these if
//! it breaks; C17's retry policy may change the last two):
//!
//! 1. `Simulation::RateLimit` uses up the mock's send allowance for
//!    `RATE_LIMIT_FOR` (5 s) from the moment it is simulated. No time
//!    passes between that and the send (setting up the window only runs
//!    until parked), so the refusal's `retry_after` is 5 s, less at most
//!    the 12 ms round trip if the mock measures it when it serves.
//! 2. The refusal arrives one round trip (12 ms) after the send, inside
//!    the first `wait(20)`. The countdown starts then and shows 5. The
//!    shown second changes about every 1000 ms after that, each change
//!    inside the next `wait(1000)`. The end, at the refill, falls inside
//!    the fifth wait.
//! 3. There is exactly one refusal, so "Slow down" starts once. Nothing
//!    sends the message again during the countdown. A send retried on its
//!    own once the wait is over (C17) reaches a refilled allowance and
//!    isn't refused, so it touches neither `Topic::SlowDown` nor the
//!    countdown's region: the last step, 3 s with no redraws, still holds.
//!    If a retry could land before the refill, a second refusal would
//!    restart the countdown, and the maps here would show it.
//! 4. The countdown's region reads only `Topic::SlowDown`. A retried
//!    send's `Messages` and `Outbox` changes never redraw it, and the
//!    status region beside it stays still throughout.

use gpui::AnyView;

use super::regions::{CountdownModel, Region, Root, StatusModel, renders, retime};
use super::*;

#[gpui::test]
fn a_fed_countdown_redraws_once_a_shown_second_until_it_ends(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let (team, general) = team_with_general(&session, cx);
    assert!(session.update(cx, |s, cx| s.simulate(Simulation::RateLimit, cx)));
    let counts = cx.update(RenderCounts::install);
    let now = session.read_with(cx, |s, cx| s.now(cx));
    let countdown =
        cx.new(|cx| Region::<CountdownModel>::timed("countdown", &session, now, retime, cx));
    let status = cx.new(|cx| Region::<StatusModel>::new("status", &session, (), cx));
    let regions: Vec<AnyView> = vec![countdown.clone().into(), status.into()];
    let _window = cx.add_window(move |_, _| Root { regions });
    cx.run_until_parked();
    let shown = |cx: &mut TestAppContext| countdown.read_with(cx, |r, _| r.feed.model().0);
    assert_eq!(shown(cx), None);
    let once = renders(&[("countdown", 1), ("root", 1)]);

    let before = counts.snapshot();
    session
        .update(cx, |s, cx| s.send_message(team, general, "hi", cx))
        .expect("on its way");
    wait(cx, 20);
    assert_eq!(shown(cx), Some(5));
    assert_eq!(counts.since(&before), once, "it starts");

    for second in [4, 3, 2, 1] {
        let before = counts.snapshot();
        wait(cx, 1000);
        assert_eq!(shown(cx), Some(second));
        assert_eq!(counts.since(&before), once, "{second} s left");
    }

    let before = counts.snapshot();
    wait(cx, 1000);
    assert_eq!(shown(cx), None, "it ended");
    assert_eq!(counts.since(&before), once, "it ends");

    let before = counts.snapshot();
    wait(cx, 3000);
    assert_eq!(counts.since(&before), renders(&[]), "the ticker stopped");
}
