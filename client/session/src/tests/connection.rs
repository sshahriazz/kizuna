//! The binding's clock: the engine polled at the wake it asks for, the
//! "Slow down" countdown redrawn while it lasts, and what the session
//! keeps for screen readers. (What the connection does is the engine's:
//! `client/engine/tests/engine/simulated/connection.rs`.)

use super::*;

/// The engine's next wake is a GPUI timer: the mock connects 300 ms in
/// with nobody polling but the timer, and views hear it. Screens show
/// content throughout (what was saved while connecting), and nothing is
/// announced at start.
#[gpui::test]
fn the_engine_is_polled_at_its_next_wake(cx: &mut TestAppContext) {
    let session = start(cx);
    let (heard, _sub) = listen(&session, cx);
    assert_eq!(session.read_with(cx, |s, _| s.status()), Status::Connecting);
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    wait(cx, 300);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert!(
        heard
            .borrow()
            .iter()
            .any(|e| matches!(e, SessionEvent::Status(s) if s.is_connected())),
        "views hear it"
    );
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    assert_eq!(said(&session, cx), None);
}

/// The same words can be said twice (a second failure).
#[gpui::test]
fn announcements_count(cx: &mut TestAppContext) {
    let session = start(cx);
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    let a = session
        .read_with(cx, |s, _| s.announcement().cloned())
        .unwrap();
    assert_eq!((a.serial, a.urgent), (2, true));
    // Both kept, so a live region drawn after them says each; only a few are kept.
    for n in 0..crate::ANNOUNCEMENTS_KEPT {
        session.update(cx, |s, cx| s.announce(format!("Said {n}."), false, cx));
    }
    let kept: Vec<u64> =
        session.read_with(cx, |s, _| s.announcements().map(|a| a.serial).collect());
    assert_eq!(kept.len(), crate::ANNOUNCEMENTS_KEPT);
    assert_eq!(kept.first(), Some(&3));
    assert!(kept.windows(2).all(|w| w[0] + 1 == w[1]));
}

/// Refused for going too fast: views hear the countdown start, its watch
/// is notified as the shown second changes, and stops once it ends.
#[gpui::test]
fn the_slow_down_countdown_redraws_until_it_ends(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let (team, general) = team_with_general(&session, cx);
    assert!(session.update(cx, |s, cx| s.simulate(Simulation::RateLimit, cx)));
    let (heard, _sub) = listen(&session, cx);
    session
        .update(cx, |s, cx| s.send_message(team, general, "hi", cx))
        .expect("on its way");
    wait(cx, 20);
    let starts = |heard: &std::cell::RefCell<Vec<SessionEvent>>| {
        heard
            .borrow()
            .iter()
            .filter(|e| **e == SessionEvent::SlowDown)
            .count()
    };
    assert_eq!(starts(&heard), 1, "the countdown starts");
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Slow down. You can send again in 5 seconds.")
    );
    let left = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, cx| s.slow_down(cx.background_executor().now()))
    };

    // The countdown's watch is notified each shown second.
    let redraws = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let counted = redraws.clone();
    let watch = session.update(cx, |s, cx| s.watch(Topic::SlowDown, cx));
    let _observe = cx.update(|cx| cx.observe(&watch, move |_, _| counted.set(counted.get() + 1)));
    wait(cx, 2000);
    assert_eq!(left(cx).map(seconds), Some(3));
    assert!(redraws.get() >= 2, "each second: {}", redraws.get());

    wait(cx, 3100);
    assert_eq!(left(cx), None);
    assert_eq!(starts(&heard), 2, "and it ends");
    redraws.set(0);
    wait(cx, 3000);
    assert_eq!(redraws.get(), 0, "the ticker stopped");
}

/// The status bar's pill.
#[test]
fn the_connection_in_words() {
    let retry_at = Moment::from_millis(5_000);
    let words = [
        (Status::Connecting, "Connecting…"),
        (
            Status::Connected {
                rtt: Duration::from_millis(12),
            },
            "Connected",
        ),
        (
            Status::Reconnecting {
                attempt: 1,
                retry_at,
            },
            "Reconnecting…",
        ),
        (
            Status::Reconnecting {
                attempt: 2,
                retry_at,
            },
            "Reconnecting (try 2)…",
        ),
        (Status::Offline, "Offline"),
        (Status::Suspended, "Connecting…"),
    ];
    for (status, said) in words {
        assert_eq!(status_label(status), said, "{status:?}");
    }
}
