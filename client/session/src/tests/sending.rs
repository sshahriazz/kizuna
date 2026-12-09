//! Sending through the session (slices 6.1, 6.3): optimistic sends,
//! refusals, Retry and the outbox.

use super::*;

/// Slice 6.1: opening a channel subscribes; a send comes back as the
/// message (once, though the push follows the reply), by the signed-in
/// person; others' messages take their place by seq, and their authors are
/// asked for in one request.
#[gpui::test]
fn messages_are_sent_and_received_in_order_once(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    session.update(cx, |s, cx| s.open_channel(general, cx));
    assert_eq!(subscribes(&sent), [vec![general]], "once");
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s.messages().subscribed().to_vec()),
        [general]
    );

    let (heard, _sub) = listen(&session, cx);
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "  hello \n", cx))
        .expect("on its way");
    assert!(session.read_with(cx, |s, _| s.messages().sending_to(general)));
    // Shown at once, as written (trimmed), by you.
    let shown = session.read_with(cx, |s, _| s.messages().outgoing_message(local).cloned());
    let shown = shown.expect("in the outbox");
    assert_eq!(
        (shown.text.as_str(), shown.author, shown.delivery),
        ("hello", me(), Delivery::Sending)
    );
    assert!(heard.borrow().contains(&SessionEvent::Messages {
        channel: general,
        added: vec![MessageKey::Local(local)],
    }));
    wait(cx, 20);
    let mine = session.read_with(cx, |s, _| s.messages().get(general)[0].clone());
    assert_eq!(
        (mine.seq, mine.text(), mine.author_id),
        (1, Some("hello"), me())
    );
    assert!(session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()));
    // The mock pushed it to this (subscribed) connection too: still once.
    assert_eq!(texts(&session, general, cx), [(1, "hello".to_owned())]);
    assert!(heard.borrow().contains(&SessionEvent::Messages {
        channel: general,
        added: vec![MessageKey::Server(mine.id)],
    }));
    assert!(heard.borrow().contains(&SessionEvent::Sent {
        channel: general,
        local,
        id: mine.id,
    }));
    assert!(
        heard
            .borrow()
            .iter()
            .any(|e| matches!(e, SessionEvent::ChannelHead { channel } if *channel == general))
    );
    assert_eq!(
        session.read_with(cx, |s, _| s
            .messages()
            .head(general)
            .map(|h| h.last_message_seq)),
        Some(1)
    );
    let name = session.read_with(cx, |s, _| s.people().name(me()));
    assert_eq!(name, "Ada", "the signed-in person, never fetched");

    // Others' messages, out of order and one twice: in order, once; one
    // request for both authors.
    heard.borrow_mut().clear();
    inject.borrow_mut().extend([
        posted(general, 3, 3, "noah", "third"),
        posted(general, 2, 2, "mei", "second"),
        posted(general, 3, 3, "noah", "third"),
    ]);
    session.update(cx, |s, cx| s.retry_now(cx));
    assert_eq!(
        texts(&session, general, cx),
        [
            (1, "hello".to_owned()),
            (2, "second".to_owned()),
            (3, "third".to_owned())
        ]
    );
    let messages_events: Vec<SessionEvent> = heard
        .borrow()
        .iter()
        .filter(|e| matches!(e, SessionEvent::Messages { .. }))
        .cloned()
        .collect();
    assert_eq!(
        messages_events,
        [SessionEvent::Messages {
            channel: general,
            added: vec![
                MessageKey::Server(Id::from_u128(3)),
                MessageKey::Server(Id::from_u128(2))
            ],
        }],
        "one event for what arrived together"
    );
    let fetches: Vec<Vec<PersonId>> = sent
        .borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Identity(IdentityCommand::FetchProfiles { ids }) => Some(ids.clone()),
            _ => None,
        })
        .collect();
    let mut both = vec![person("mei"), person("noah")];
    both.sort();
    assert_eq!(fetches, [both]);
    assert!(session.read_with(cx, |s, _| s.people().pending(person("mei"))));
    wait(cx, 20);
    assert!(heard.borrow().contains(&SessionEvent::People));
    let names = session.read_with(cx, |s, _| {
        (
            s.people().name(person("mei")),
            s.people().name(person("noah")),
        )
    });
    assert_eq!(names, ("Mei Chen".to_owned(), "Noah Williams".to_owned()));

    // More from them: not asked again.
    inject
        .borrow_mut()
        .push(posted(general, 4, 4, "mei", "fourth"));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    let asked = sent
        .borrow()
        .iter()
        .filter(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
        .count();
    assert_eq!(asked, 1);

    // Signing out forgets them.
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    assert!(texts(&session, general, cx).is_empty());
    assert_eq!(
        session.read_with(cx, |s, _| s.people().name(person("mei"))),
        SOMEONE
    );
}

/// A send that can't go says why, before or after the server.
#[gpui::test]
fn refused_sends_say_why(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    let blank = session.update(cx, |s, cx| s.send_message(team, general, " \n\t", cx));
    assert_eq!(blank, Err(Refusal::Invalid(messages::EMPTY_BODY.into())));
    assert!(
        !sent
            .borrow()
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }))),
        "checked here first"
    );
    // A channel this person can't post in, known to the store: refused
    // here. (The store takes a list from a fetch: ask, then answer it
    // before the mock does.)
    let fetch_id = session
        .update(cx, |s, cx| s.fetch_channels(team, cx))
        .unwrap();
    let mut list = session.read_with(cx, |s, _| s.channels().get(team).unwrap().clone());
    let mut ch = list.channel(general).unwrap().clone();
    ch.can_post = false;
    list.add_channel(&ch);
    inject.borrow_mut().push(Event::Reply(
        fetch_id,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    session.update(cx, |s, cx| s.retry_now(cx));
    let read_only = session.update(cx, |s, cx| s.send_message(team, general, "hi", cx));
    assert_eq!(
        read_only,
        Err(Refusal::Forbidden(messages::CANNOT_POST.into()))
    );
    assert!(
        session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()),
        "refused here: nothing shows"
    );
    // Unknown to the store: the server's refusal, kept failed with why
    // (Slice 6.3), and heard once.
    let unknown = session
        .update(cx, |s, cx| {
            s.send_message(team, Id::from_u128(0x0e1e), "hi", cx)
        })
        .expect("on its way");
    wait(cx, 20);
    let failed = session.read_with(cx, |s, _| {
        s.messages()
            .outgoing_message(unknown)
            .map(|o| o.delivery.clone())
    });
    let Some(Delivery::Failed(why)) = failed else {
        panic!("failed, got {failed:?}")
    };
    assert_eq!(
        coded(&why),
        Some((ErrorCode::Forbidden, messages::CANNOT_POST.into()))
    );
    let heard = session.read_with(cx, |s, _| s.announcement().cloned());
    let heard = heard.expect("announced");
    assert_eq!(heard.text.as_ref(), NOT_SENT);
    assert!(!heard.urgent, "politely");
    // Deleted: gone, never sent.
    assert!(session.update(cx, |s, cx| s.discard_message(unknown, cx)));
    assert!(session.read_with(cx, |s, _| {
        s.messages()
            .outgoing(Id::from_u128(0x0e1e))
            .next()
            .is_none()
    }));
}

/// Sample mode has no account: you are the mock's person, so a send goes,
/// by them.
#[gpui::test]
fn sample_mode_sends_as_the_mock_s_person(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "hi", cx))
        .expect("on its way");
    let author = session.read_with(cx, |s, _| {
        s.messages().outgoing_message(local).map(|o| o.author)
    });
    assert_eq!(author, Some(kizuna_client_core::mock::ME_ID));
    wait(cx, 20);
    let last = session.read_with(cx, |s, _| {
        s.messages()
            .get(general)
            .last()
            .map(|m| (m.author_id, m.text().map(str::to_owned)))
    });
    assert_eq!(
        last,
        Some((kizuna_client_core::mock::ME_ID, Some("hi".to_owned())))
    );
}

/// Live with nobody signed in (no account, no welcomed person): a send has
/// no author, so it is refused here, never sent with an empty one.
#[gpui::test]
fn live_with_nobody_signed_in_refuses_to_send(cx: &mut TestAppContext) {
    let backend = Injecting::new(MockBackend::connected());
    let sent = backend.sent.clone();
    let session = live_on(Box::new(backend), None, Host::default(), cx);
    let (team, general, _) = team_with_channels(&session, cx);
    let refused = session.update(cx, |s, cx| s.send_message(team, general, "hi", cx));
    assert_eq!(refused, Err(Refusal::NotSignedIn));
    assert!(
        !sent
            .borrow()
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }))),
        "nothing sent"
    );
    assert!(session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()));
}

/// Slice 6.3: Retry sends a failed message again under its command id, so
/// with the same idempotency key: the server (here the mock, which keeps
/// each send by id) answers a send that did commit, its answer lost, with
/// that same message: shown once, never posted twice.
#[gpui::test]
fn retry_sends_again_with_the_same_key(cx: &mut TestAppContext) {
    let backend = Injecting::new(MockBackend::connected());
    let (lost, resent, ids) = (
        backend.lost.clone(),
        backend.resent.clone(),
        backend.ids.clone(),
    );
    let session = live_on(Box::new(backend), Some(ada()), Host::default(), cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);

    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "once", cx))
        .unwrap();
    let command = *ids.borrow().last().unwrap();
    lost.borrow_mut().push(command);
    wait(cx, 20);
    let delivery = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, _| {
            s.messages()
                .outgoing_message(local)
                .map(|o| o.delivery.clone())
        })
    };
    assert!(matches!(delivery(cx), Some(Delivery::Failed(_))));
    assert!(
        texts(&session, general, cx).is_empty(),
        "nothing heard back"
    );
    assert_eq!(said(&session, cx).as_deref(), Some(NOT_SENT));

    // Retry: the same command id (the same key); the stored answer.
    assert!(session.update(cx, |s, cx| s.retry_message(local, cx)));
    assert_eq!(delivery(cx), Some(Delivery::Sending));
    assert!(
        !session.update(cx, |s, cx| s.retry_message(local, cx)),
        "on its way"
    );
    wait(cx, 20);
    assert_eq!(*resent.borrow(), [command]);
    assert_eq!(delivery(cx), None, "the message now");
    assert_eq!(texts(&session, general, cx), [(1, "once".to_owned())]);
    // Posted once: the next message is the second.
    session
        .update(cx, |s, cx| s.send_message(team, general, "next", cx))
        .unwrap();
    wait(cx, 20);
    assert_eq!(
        texts(&session, general, cx),
        [(1, "once".to_owned()), (2, "next".to_owned())]
    );
}

/// Slice 6.3: written while not connected, your message shows queued, and
/// sending once the connection is back.
#[gpui::test]
fn a_send_waits_queued_while_offline(cx: &mut TestAppContext) {
    let (session, _, _) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx);
    });
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "later", cx))
        .unwrap();
    let delivery = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, _| {
            s.messages()
                .outgoing_message(local)
                .map(|o| o.delivery.clone())
        })
    };
    assert_eq!(delivery(cx), Some(Delivery::Queued));
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx);
    });
    wait(cx, 2_000);
    assert_eq!(delivery(cx), None);
    assert_eq!(texts(&session, general, cx), [(1, "later".to_owned())]);
}
