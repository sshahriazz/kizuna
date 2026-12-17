//! Messages, profiles and history (slices 6.1-6.3).

use std::time::Duration;

use crate::time::Moment;

use super::*;
use crate::backend::{
    History, HistoryAnchor, IdentityCommand, IdentityReply, Invite, Profile, Push, Refusal,
    messages, profiles,
};

/// Slice 6.1: sending checks the body and posting rights, sequences
/// each channel, and posts to subscribers after the reply; subscribing
/// keeps what can be seen.
#[test]
fn messages_are_sent_sequenced_and_pushed_to_subscribers() {
    let mut b = MockBackend::connected();
    let w = make(&mut b, "Acme", WorkspaceKind::Team);
    let list = fetch(&mut b, w.id);
    let general = list.channel_named("general").unwrap().id;
    let random = list.channel_named("random").unwrap().id;

    // Not subscribed: the reply and the head, no message.
    let (id, events) = exchange(&mut b, say(general, "  hello  "));
    let Some(Event::Reply(got, Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 1, .. })))) =
        events.first()
    else {
        panic!("sent first: {events:?}")
    };
    assert_eq!(*got, id);
    assert!(matches!(
        events.as_slice(),
        [_, Event::Pushed(Push::ChannelHeadAdvanced(h))] if h.channel_id == general && h.last_message_seq == 1
    ));

    let (id, events) = exchange(
        &mut b,
        Command::Messaging(MessagingCommand::SubscribeChannels {
            channels: vec![general, foreign_id(7)],
        }),
    );
    assert_eq!(
        events,
        [Event::Reply(
            id,
            Ok(Reply::Messaging(MessagingReply::Subscribed {
                channels: vec![general],
                refused: vec![foreign_id(7)],
            }))
        )]
    );
    let (id, events) = exchange(&mut b, say(general, "again"));
    let Event::Reply(
        _,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: sent, seq: 2, ..
        })),
    ) = &events[0]
    else {
        panic!("sent: {events:?}")
    };
    let Event::Pushed(Push::MessagePosted(m, _)) = &events[1] else {
        panic!("posted after the reply: {events:?}")
    };
    assert_eq!(
        (&m.id, m.seq, m.text(), m.author_id),
        (sent, 2, Some("again"), crate::mock::ME_ID)
    );
    assert!(m.send_key.is_some(), "yours: it names your send (O7)");
    assert_eq!(m.send_key, b.key(id));
    // Sent again with the same id: the same answer, nothing posted.
    let t = Moment::ZERO;
    b.dispatch(id, say(general, "again"), t);
    let events = b.poll(t + BASE_RTT);
    assert!(
        matches!(
            events.as_slice(),
            [Event::Reply(
                _,
                Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 2, .. }))
            )]
        ),
        "{events:?}"
    );
    // Each channel has its own sequence; another channel's isn't pushed.
    let (_, events) = exchange(&mut b, say(random, "elsewhere"));
    assert!(matches!(
        events.as_slice(),
        [
            Event::Reply(
                _,
                Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 1, .. }))
            ),
            Event::Pushed(Push::ChannelHeadAdvanced(_))
        ]
    ));

    // The body rule and posting rights, as the server checks them.
    assert_eq!(
        answer(&mut b, say(general, " \n ")),
        refused(ErrorCode::Invalid, messages::EMPTY_BODY)
    );
    assert_eq!(
        answer(&mut b, say(general, &"a".repeat(messages::BODY_MAX + 1))),
        refused(ErrorCode::Invalid, messages::BODY_TOO_LONG)
    );
    assert_eq!(
        answer(&mut b, say(foreign_id(7), "hi")),
        refused(ErrorCode::Forbidden, messages::CANNOT_POST)
    );
    assert_eq!(
        answer(
            &mut b,
            Command::Messaging(MessagingCommand::SubscribeChannels {
                channels: vec![general; messages::SUBSCRIBE_MAX + 1],
            })
        ),
        refused(ErrorCode::Invalid, messages::TOO_MANY_CHANNELS)
    );
}

/// A member of someone's community can't post in #rules; joining moved
/// #general on (its "joined" message).
#[test]
fn members_post_where_the_base_role_may() {
    let mut b = MockBackend::connected();
    let mine = make(&mut b, "Mine", WorkspaceKind::Team);
    let community = Workspace {
        id: foreign_id(5),
        owner_id: crate::mock::person_id("someone"),
        kind: WorkspaceKind::Community,
        default_channel: None,
        ..mine.clone()
    };
    assert_ne!(community.id, mine.id);
    b.add_invite_to(
        community.clone(),
        Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: community.id,
            created_by: crate::mock::person_id("someone"),
            created_by_name: "Grace".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 1,
            revoked: false,
        },
    );
    answer(
        &mut b,
        Command::Directory(DirectoryCommand::AcceptInvite {
            code: "8XK2PQ7M4D9R".into(),
        }),
    )
    .unwrap();
    let list = fetch(&mut b, community.id);
    let rules = list.channel_named("rules").unwrap().id;
    let general = list.channel_named("general").unwrap().id;
    assert_eq!(
        answer(&mut b, say(rules, "hi")),
        refused(ErrorCode::Forbidden, messages::CANNOT_POST)
    );
    let (_, events) = exchange(&mut b, say(general, "hi"));
    assert!(
        matches!(
            &events[0],
            Event::Reply(
                _,
                Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 2, .. }))
            )
        ),
        "after the joined message: {events:?}"
    );
}

#[test]
fn profiles_are_the_mock_people_s() {
    let mut b = MockBackend::connected();
    let Ok(Reply::Identity(IdentityReply::Profiles(found))) = answer(
        &mut b,
        Command::Identity(IdentityCommand::FetchProfiles {
            ids: ["mei", "nobody", "mei", "ada"]
                .map(crate::mock::person_id)
                .to_vec(),
        }),
    ) else {
        panic!("profiles")
    };
    let names: Vec<String> = found.iter().map(Profile::name).collect();
    assert_eq!(names, ["Mei Chen", "Ada Okafor"]);
    assert_eq!(found[0].username, "mei.chen");
    assert_eq!(
        answer(
            &mut b,
            Command::Identity(IdentityCommand::FetchProfiles {
                ids: vec![foreign_id(1); profiles::PROFILES_MAX + 1],
            })
        ),
        refused(ErrorCode::Invalid, profiles::TOO_MANY_PROFILES)
    );
}

/// Posting counts against the same allowance as the samples' posts.
#[test]
fn sending_is_rate_limited() {
    let mut b = MockBackend::connected();
    let w = make(&mut b, "Acme", WorkspaceKind::Team);
    let general = fetch(&mut b, w.id).channel_named("general").unwrap().id;
    let t = Moment::ZERO;
    assert!(b.simulate(Simulation::RateLimit, t));
    let id = b.send(say(general, "hi"), t);
    assert!(matches!(
        b.poll(t + BASE_RTT).as_slice(),
        [Event::Reply(got, Err(e))] if *got == id && e.is_rate_limited()
    ));

    // Slice 6.3: Retry once the limit is over sends it under its id
    // (refused, it kept nothing): posted now, once.
    let later = t + RATE_LIMIT_FOR + Duration::from_secs(1);
    b.resend(id, say(general, "hi"), later);
    // On its way: left to its first answer.
    b.resend(id, say(general, "hi"), later);
    let events = b.poll(later + BASE_RTT);
    let replies: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, Event::Reply(..)))
        .collect();
    assert!(
        matches!(
            replies.as_slice(),
            [Event::Reply(
                got,
                Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 1, .. }))
            )] if *got == id
        ),
        "{events:?}"
    );
    // Again: the same answer, nothing more posted.
    b.resend(id, say(general, "hi"), later);
    assert!(matches!(
        b.poll(later + BASE_RTT * 2).as_slice(),
        [Event::Reply(got, Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 1, .. })))] if *got == id
    ));
    // Never sent: can't be sent again.
    b.resend(9_999, say(general, "hi"), later);
    assert_eq!(
        b.poll(later + BASE_RTT * 2),
        [Event::Reply(
            9_999,
            Err(BackendError::Refused(Refusal::NotResent))
        )]
    );
}

/// Slice 6.3: offline, a command sent again waits in the outbox like a
/// new one.
#[test]
fn a_resend_waits_while_offline() {
    let mut b = MockBackend::connected();
    let t = Moment::ZERO;
    let id = b.send(Command::Ping, t);
    b.poll(t + BASE_RTT);
    b.simulate(Simulation::Network(Network::Offline), t + BASE_RTT);
    b.poll(t + BASE_RTT);
    b.resend(id, Command::Ping, t + BASE_RTT);
    assert_eq!(b.poll(t + BASE_RTT), [Event::Queued(id)]);
    assert_eq!(b.queued(), 1);
}

/// Slice 6.2: history pages, read as the server reads them.
#[test]
fn history_is_read_in_pages_from_any_anchor() {
    let mut b = MockBackend::connected().with_history(300);
    let w = make(&mut b, "Acme", WorkspaceKind::Team);
    let general = fetch(&mut b, w.id).channel_named("general").unwrap().id;
    let page = |b: &mut MockBackend, anchor: HistoryAnchor, limit: u32| {
        let Ok(Reply::Messaging(MessagingReply::History(h))) = answer(
            b,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel: general,
                anchor,
                limit,
            }),
        ) else {
            panic!("a page")
        };
        let seqs: Vec<u64> = h.messages.iter().map(|m| m.seq).collect();
        (
            seqs.first().copied(),
            seqs.last().copied(),
            seqs.len(),
            h.more_before,
            h.more_after,
            h.last_seq,
        )
    };
    let max = messages::HISTORY_PAGE_MAX as usize;
    // The newest page; 0 (and too many) mean a full page.
    assert_eq!(
        page(&mut b, HistoryAnchor::Latest, 0),
        (Some(181), Some(300), max, true, false, 300)
    );
    assert_eq!(page(&mut b, HistoryAnchor::Latest, 10_000).2, max);
    assert_eq!(
        page(&mut b, HistoryAnchor::Before(181), 100),
        (Some(81), Some(180), 100, true, true, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::Before(30), 100),
        (Some(1), Some(29), 29, false, true, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::After(250), 100),
        (Some(251), Some(300), 50, true, false, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::After(300), 100),
        (None, None, 0, true, false, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::AroundSeq(100), 10),
        (Some(95), Some(104), 10, true, true, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::AroundSeq(2), 10),
        (Some(1), Some(10), 10, false, true, 300)
    );
    // Around a message by its id; a message that isn't there.
    let Ok(Reply::Messaging(MessagingReply::History(h))) = answer(
        &mut b,
        Command::Messaging(MessagingCommand::FetchHistory {
            channel: general,
            anchor: HistoryAnchor::AroundSeq(299),
            limit: 1,
        }),
    ) else {
        panic!("a page")
    };
    assert_eq!(
        page(&mut b, HistoryAnchor::AroundId(h.messages[0].id), 3),
        (Some(298), Some(300), 3, true, false, 300)
    );
    // A seq past either end is the nearest one (C32: as the server).
    assert_eq!(
        page(&mut b, HistoryAnchor::AroundSeq(0), 10),
        (Some(1), Some(10), 10, false, true, 300)
    );
    assert_eq!(
        page(&mut b, HistoryAnchor::AroundSeq(301), 10),
        (Some(291), Some(300), 10, true, false, 300)
    );
    assert_eq!(
        answer(
            &mut b,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel: general,
                anchor: HistoryAnchor::AroundId(foreign_id(1)),
                limit: 0,
            })
        ),
        refused(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE)
    );

    // What's sent joins the history, after what was there.
    let (_, events) = exchange(&mut b, say(general, "newest"));
    assert!(matches!(
        events.first(),
        Some(Event::Reply(
            _,
            Ok(Reply::Messaging(MessagingReply::MessageSent {
                seq: 301,
                ..
            }))
        ))
    ));
    let Ok(Reply::Messaging(MessagingReply::History(h))) = answer(
        &mut b,
        Command::Messaging(MessagingCommand::FetchHistory {
            channel: general,
            anchor: HistoryAnchor::Latest,
            limit: 2,
        }),
    ) else {
        panic!("a page")
    };
    assert_eq!(h.messages[1].text(), Some("newest"));
    assert!(h.messages[0].created_at_ms <= h.messages[1].created_at_ms);
    assert!(h.messages[0].text().is_some(), "seeded");

    // A channel that isn't there (or not visible) can't be read; an
    // empty one has no messages yet.
    assert_eq!(
        answer(
            &mut b,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel: foreign_id(7),
                anchor: HistoryAnchor::Latest,
                limit: 0,
            })
        ),
        refused(ErrorCode::Forbidden, messages::CANNOT_READ)
    );
    let mut empty = MockBackend::connected();
    let w = make(&mut empty, "Quiet", WorkspaceKind::Team);
    let general = fetch(&mut empty, w.id).channel_named("general").unwrap().id;
    assert_eq!(
        answer(
            &mut empty,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel: general,
                anchor: HistoryAnchor::Latest,
                limit: 0,
            })
        ),
        Ok(Reply::Messaging(
            MessagingReply::History(History::default())
        ))
    );
}
