//! Subscriptions and history through the session (slices 6.1, 6.2).

use super::*;

/// The open channel and the 20 most recently opened are subscribed; on
/// every signed-in connection they are subscribed again, and authors the
/// server didn't know are asked for again.
#[gpui::test]
fn subscriptions_follow_what_is_opened_and_come_back_on_welcome(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let (_, general, random) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| {
        s.open_channel(general, cx);
        s.open_channel(random, cx);
        // Back to #general: the same set, nothing sent.
        s.open_channel(general, cx);
    });
    assert_eq!(subscribes(&sent), [vec![general], vec![random, general]]);
    for n in 0..RECENT {
        session.update(cx, |s, cx| {
            s.open_channel(Id::from_u128(0xc00 + n as u128), cx)
        });
    }
    let last = subscribes(&sent).pop().unwrap();
    assert_eq!(last.len(), RECENT + 1);
    assert!(last.len() <= messages::SUBSCRIBE_MAX);
    assert_eq!(last[0], Id::from_u128(0xc00 + (RECENT as u128 - 1)));
    assert!(
        last.contains(&general) && !last.contains(&random),
        "the least recent goes"
    );

    // Someone the server doesn't know.
    inject
        .borrow_mut()
        .push(posted(general, 1, 1, "stranger", "hi"));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s.people().name(person("stranger"))),
        SOMEONE
    );

    let before = subscribes(&sent).len();
    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some(me()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    let again = subscribes(&sent);
    assert_eq!(again.len(), before + 1, "subscribed again");
    assert_eq!(again.last(), Some(&last));
    assert!(
        sent.borrow().iter().rev().any(|c| matches!(
            c,
            Command::Identity(IdentityCommand::FetchProfiles { ids })
                if ids == &[person("stranger")]
        )),
        "asked for again"
    );
}

/// Slice 6.2: opening a channel loads its newest page (once) and its
/// authors; scrolling up loads older pages; a reconnect catches up.
#[gpui::test]
fn history_loads_through_the_session(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in_with(MockBackend::connected().with_history(500), cx);
    let (_, general, random) = team_with_channels(&session, cx);
    let (events, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    assert!(session.read_with(cx, |s, _| {
        let w = s.messages().window(general).unwrap();
        !w.is_loaded() && w.loading_newer()
    }));
    wait(cx, 20);
    assert_eq!(loaded(&session, general, cx), (381, 500, 120));
    assert_eq!(history_asked(&sent), [HistoryAnchor::Latest]);
    assert!(events.borrow().iter().any(
        |e| matches!(e, SessionEvent::Messages { channel, added } if *channel == general && added.is_empty())
    ));
    // The authors are asked for, and named.
    wait(cx, 20);
    assert!(
        sent.borrow()
            .iter()
            .any(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
    );
    let author = session.read_with(cx, |s, _| s.messages().get(general)[0].author_id);
    assert_ne!(
        session.read_with(cx, |s, _| s.people().name(author)),
        SOMEONE
    );

    // Scrolling up: one page at a time.
    let asked = session.update(cx, |s, cx| {
        (s.load_older(general, cx), s.load_older(general, cx))
    });
    assert_eq!(asked, (true, false));
    wait(cx, 20);
    assert_eq!(loaded(&session, general, cx), (261, 500, 240));
    // Another channel and back: kept, nothing asked again.
    session.update(cx, |s, cx| {
        s.open_channel(random, cx);
        s.open_channel(general, cx);
    });
    wait(cx, 20);
    assert_eq!(history_asked(&sent).len(), 3, "#random's newest only");
    assert_eq!(loaded(&session, general, cx).2, 240);

    // A reconnect: what came after, for each window at the newest.
    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some(me()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    let asked = history_asked(&sent);
    assert!(asked[3..].contains(&HistoryAnchor::After(500)), "{asked:?}");
    assert_eq!(loaded(&session, general, cx), (261, 500, 240));
    assert!(session.read_with(cx, |s, _| {
        s.messages().window(general).unwrap().at_latest()
    }));
    // Nothing more to jump to.
    assert!(!session.update(cx, |s, cx| s.jump_to_present(general, cx)));
}
