//! What views hear: each poll's topics and notices as [`SessionEvent`]s
//! (a topic once per poll, what arrived live with its channel's change),
//! and what the binding answers itself (invite previews and links, HTTP
//! beside the connection). What the engine decides is tested in
//! `client/engine/tests/engine`.

use super::*;

fn messages_events(heard: &Shared<SessionEvent>) -> Vec<SessionEvent> {
    heard
        .borrow()
        .iter()
        .filter(|e| matches!(e, SessionEvent::Messages { .. }))
        .cloned()
        .collect()
}

/// A send and what comes back, as events: the channel's change with what
/// arrived (yours at once, then the server's), the subscriptions, the
/// reply, the send landing, the head, and names arriving.
#[gpui::test]
fn topics_and_notices_become_events(cx: &mut TestAppContext) {
    let (session, inject) = signed_in(cx);
    let (heard, _sub) = listen(&session, cx);
    let (team, general) = team_with_general(&session, cx);
    assert!(heard.borrow().contains(&SessionEvent::Workspaces));
    assert!(
        heard
            .borrow()
            .contains(&SessionEvent::Channels { workspace: team })
    );
    assert!(heard.borrow().contains(&SessionEvent::Outbox));
    session.update(cx, |s, cx| s.open_channel(general, cx));
    assert!(heard.borrow().contains(&SessionEvent::Subscriptions));
    wait(cx, 20);

    heard.borrow_mut().clear();
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "hello", cx))
        .expect("on its way");
    assert_eq!(
        messages_events(&heard),
        [SessionEvent::Messages {
            channel: general,
            added: vec![MessageKey::Local(local)],
        }],
        "shown at once"
    );
    wait(cx, 20);
    let mine = session.read_with(cx, |s, _| s.messages().get(general)[0].id);
    let heard_now = heard.borrow().clone();
    assert!(heard_now.contains(&SessionEvent::Messages {
        channel: general,
        added: vec![MessageKey::Server(mine)],
    }));
    assert!(heard_now.contains(&SessionEvent::Sent {
        channel: general,
        local,
        id: mine,
    }));
    assert!(heard_now.contains(&SessionEvent::ChannelHead { channel: general }));
    assert!(heard_now.iter().any(|e| matches!(
        e,
        SessionEvent::Reply(_, Ok(Reply::Messaging(MessagingReply::MessageSent { id, .. })))
            if *id == mine
    )));

    // Arrived in one poll, out of order and one twice: one event, with
    // what arrived, in the order it came.
    heard.borrow_mut().clear();
    inject.borrow_mut().extend([
        posted(general, 3, 3, "noah", "third"),
        posted(general, 2, 2, "mei", "second"),
        posted(general, 3, 3, "noah", "third"),
    ]);
    session.update(cx, |s, cx| s.retry_now(cx));
    assert_eq!(
        messages_events(&heard),
        [SessionEvent::Messages {
            channel: general,
            added: vec![
                MessageKey::Server(Id::from_u128(3)),
                MessageKey::Server(Id::from_u128(2))
            ],
        }],
        "one event for what arrived together"
    );
    wait(cx, 20);
    assert!(heard.borrow().contains(&SessionEvent::People));
}

/// The simulation has no server to preview invites at, nor links to
/// share: the binding says so without asking.
#[gpui::test]
fn the_simulation_has_no_invite_previews_or_links(cx: &mut TestAppContext) {
    let session = start(cx);
    let preview = session.read_with(cx, |s, cx| s.preview_invite("8XK2-PQ7M-4D9R", cx));
    let failed = cx.foreground_executor().block_on(preview).unwrap_err();
    assert_eq!(failed.code, Some(InviteErrorCode::Unavailable));
    assert_eq!(
        session.read_with(cx, |s, _| s.invite_link("8XK2PQ7M4D9R")),
        None
    );
}
