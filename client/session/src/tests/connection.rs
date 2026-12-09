//! The connection through the session: connecting, offline and back, a
//! server restart, announcements, "Slow down".

use super::*;

/// It connects by itself; screens show content throughout (what was saved
/// while connecting), and nothing is announced at start.
#[gpui::test]
fn it_connects_at_start(cx: &mut TestAppContext) {
    let session = start(cx);
    assert_eq!(session.read_with(cx, |s, _| s.status()), Status::Connecting);
    wait(cx, 300);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    assert_eq!(said(&session, cx), None);
}

/// Offline: screens show the offline banner, screen readers hear it,
/// commands wait (each one's dialog can say so); back online, they go out
/// and that is announced too.
#[gpui::test]
fn offline_and_back(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx)
    });
    cx.run_until_parked();
    assert_eq!(shown(&session, cx), ScreenState::Offline);
    assert!(said(&session, cx).unwrap().starts_with("You're offline."));

    let id = session
        .update(cx, |s, cx| {
            s.create_workspace("Later", WorkspaceKind::Team, cx)
        })
        .expect("sent");
    assert_eq!(
        session.read_with(cx, |s, _| (s.waiting(), s.is_waiting(id))),
        (1, true)
    );

    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        shown(&session, cx),
        ScreenState::Reconnecting,
        "connecting again after being down"
    );
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = replies.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, e: &SessionEvent, _| {
            heard.borrow_mut().push(e.clone())
        })
    });
    wait(cx, 300);
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Connected again. Sending 1 waiting message.")
    );
    assert!(!session.read_with(cx, |s, _| s.is_waiting(id)), "went out");
    wait(cx, 12);
    assert!(replies.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))))
            if *got == id && w.name == "Later"
    )));
    assert_eq!(session.read_with(cx, |s, _| s.unanswered()), 0);
}

/// A server restart: reconnecting (announced once), backing off, then back.
#[gpui::test]
fn a_server_restart(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| s.simulate(Simulation::RestartServer, cx));
    cx.run_until_parked();
    assert_eq!(shown(&session, cx), ScreenState::Reconnecting);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…")
    );
    wait(cx, 1000);
    let status = session.read_with(cx, |s, _| s.status());
    assert_eq!(status_label(status), "Reconnecting (try 2)…");
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…"),
        "said once, not per attempt"
    );
    wait(cx, 2000);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(said(&session, cx).as_deref(), Some("Connected again."));
    assert_eq!(shown(&session, cx), ScreenState::Populated);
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
}

/// Refused for going too fast: screen readers hear "Slow down" once (not
/// that the message failed), and the countdown runs until sends may go
/// again.
#[gpui::test]
fn going_too_fast_says_slow_down_and_counts_down(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    assert!(session.update(cx, |s, cx| s.simulate(Simulation::RateLimit, cx)));
    let send = |session: &Entity<Session>, cx: &mut TestAppContext| {
        session
            .update(cx, |s, cx| s.send_message(team, general, "hi", cx))
            .expect("on its way")
    };
    send(&session, cx);
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = replies.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, event: &SessionEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
    });
    wait(cx, 20);
    let answers: Vec<SessionEvent> = replies
        .borrow()
        .iter()
        .filter(|e| matches!(e, SessionEvent::Reply(..)))
        .cloned()
        .collect();
    assert!(matches!(
        answers.as_slice(),
        [SessionEvent::Reply(_, Err(e))] if e.is_rate_limited()
    ));
    assert!(
        replies.borrow().contains(&SessionEvent::SlowDown),
        "the countdown starts"
    );
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Slow down. You can send again in 5 seconds.")
    );
    let left = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, cx| s.slow_down(cx.background_executor().now()))
    };
    assert_eq!(left(cx).map(seconds), Some(5));

    // A second refusal while slowed isn't announced again.
    send(&session, cx);
    wait(cx, 20);
    let serial = session.read_with(cx, |s, _| s.announcement().map(|a| a.serial));
    assert_eq!(serial, Some(1));

    wait(cx, 2000);
    assert_eq!(left(cx).map(seconds), Some(3));
    wait(cx, 3000);
    assert_eq!(left(cx), None);
}
