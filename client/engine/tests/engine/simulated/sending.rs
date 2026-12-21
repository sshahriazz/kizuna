//! Sending on the simulation (slices 6.1, 6.3): optimistic sends,
//! refusals, Retry and the outbox.

use kizuna_client_core::backend::{
    ConversationReply, Network, Refusal, Reply, SOMEONE, SignedOutReason, Simulation, messages,
};
use kizuna_client_engine::{Effect, Notice, Outcome, Topic};
use kizuna_client_store::{Delivery, LocalId, MessageKey, NOT_SENT};

use super::*;

fn posted_as(outcome: Outcome) -> LocalId {
    match outcome {
        Outcome::Posted(local) => local,
        other => panic!("not on its way: {other:?}"),
    }
}

fn delivery(h: &Host, local: LocalId) -> Option<Delivery> {
    h.messages()
        .outgoing_message(local)
        .map(|o| o.delivery.clone())
}

fn sends(wire: &Wire) -> usize {
    wire.sent()
        .iter()
        .filter(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })))
        .count()
}

/// Slice 6.1: opening a channel subscribes; a send comes back as the
/// message (once, though the push follows the reply), by the signed-in
/// person; others' messages take their place by seq, and their authors are
/// asked for in one request.
#[test]
fn messages_are_sent_and_received_in_order_once() {
    let (mut h, wire) = signed_in_live();
    let (team, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    open(&mut h, general);
    assert_eq!(subscribes(&wire), [vec![general]], "once");
    h.wait(20);
    assert_eq!(h.messages().subscribed().to_vec(), [general]);

    h.forget();
    let local = posted_as(send(&mut h, team, general, "  hello \n"));
    assert!(h.messages().sending_to(general));
    // Shown at once, as written (trimmed), by you.
    let shown = h.messages().outgoing_message(local).cloned().unwrap();
    assert_eq!(
        (shown.body.text(), shown.author, shown.delivery),
        ("hello", ada(), Delivery::Sending)
    );
    assert!(h.heard(Topic::Messages(general)) > 0);
    assert_eq!(h.arrived(general), [MessageKey::Local(local)]);
    h.wait(20);
    let mine = h.messages().get(general)[0].clone();
    assert_eq!(
        (mine.seq, mine.text(), mine.author_id),
        (1, Some("hello"), ada())
    );
    assert!(h.messages().outgoing(general).next().is_none());
    // The mock pushed it to this (subscribed) connection too: still once.
    assert_eq!(texts(&h, general), [(1, "hello".to_owned())]);
    assert!(h.arrived(general).contains(&MessageKey::Server(mine.id)));
    assert!(h.notices.contains(&Notice::Sent {
        channel: general,
        local,
        id: mine.id,
    }));
    assert!(h.heard(Topic::Head(general)) > 0);
    assert_eq!(
        h.messages().head(general).map(|hd| hd.last_message_seq),
        Some(1)
    );
    assert_eq!(
        h.people().name(ada()),
        "Ada",
        "the signed-in person, never fetched"
    );

    // Others' messages, out of order and one twice: in order, once; one
    // request for both authors.
    h.forget();
    wire.inject([
        posted(general, 3, 3, "noah", "third"),
        posted(general, 2, 2, "mei", "second"),
        posted(general, 3, 3, "noah", "third"),
    ]);
    h.poll();
    assert_eq!(
        texts(&h, general),
        [
            (1, "hello".to_owned()),
            (2, "second".to_owned()),
            (3, "third".to_owned())
        ]
    );
    assert_eq!(h.heard(Topic::Messages(general)), 1, "one change");
    assert_eq!(
        h.arrived(general),
        [
            MessageKey::Server(Id::from_u128(3)),
            MessageKey::Server(Id::from_u128(2))
        ],
        "what arrived together, in the order it came"
    );
    let mut both = vec![person("mei"), person("noah")];
    both.sort();
    assert_eq!(profiles_asked(&wire), [both]);
    assert!(h.people().pending(person("mei")));
    h.wait(20);
    assert!(h.heard(Topic::People) > 0);
    assert_eq!(
        (
            h.people().name(person("mei")),
            h.people().name(person("noah"))
        ),
        ("Mei Chen".to_owned(), "Noah Williams".to_owned())
    );

    // More from them: not asked again.
    wire.inject([posted(general, 4, 4, "mei", "fourth")]);
    h.poll();
    h.wait(20);
    assert_eq!(profiles_asked(&wire).len(), 1);

    // Signing out forgets them.
    wire.inject([Event::SignedOut(SignedOutReason::Revoked)]);
    h.poll();
    assert!(texts(&h, general).is_empty());
    assert_eq!(h.people().name(person("mei")), SOMEONE);
}

/// A send that can't go says why, before or after the server.
#[test]
fn refused_sends_say_why() {
    let (mut h, wire) = signed_in_live();
    let (team, general, _) = team_with_channels(&mut h);
    assert_eq!(
        send(&mut h, team, general, " \n\t"),
        Outcome::Refused(Refusal::Invalid(messages::EMPTY_BODY.into()))
    );
    assert_eq!(sends(&wire), 0, "checked here first");
    // A channel this person can't post in, known to the store: refused
    // here. (The store takes a list from a fetch: ask, then answer it
    // before the mock does.)
    let fetch = h.ask(Intent::FetchChannels { workspace: team });
    let mut list = h.channels().get(team).unwrap().clone();
    let mut read_only = list.channel(general).unwrap().clone();
    read_only.can_post = false;
    list.add_channel(&read_only);
    wire.inject([Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    )]);
    h.poll();
    assert_eq!(
        send(&mut h, team, general, "hi"),
        Outcome::Refused(Refusal::Forbidden(messages::CANNOT_POST.into()))
    );
    assert!(
        h.messages().outgoing(general).next().is_none(),
        "refused here: nothing shows"
    );
    // Unknown to the store: the server's refusal, kept failed with why
    // (Slice 6.3), and heard once.
    let elsewhere = Id::from_u128(0x0e1e);
    let unknown = posted_as(send(&mut h, team, elsewhere, "hi"));
    h.forget();
    h.wait(20);
    let Some(Delivery::Failed(why)) = delivery(&h, unknown) else {
        panic!("failed, got {:?}", delivery(&h, unknown))
    };
    assert_eq!(
        coded(&why),
        Some((ErrorCode::Forbidden, messages::CANNOT_POST.into()))
    );
    assert_eq!(h.said(), Some(NOT_SENT));
    assert_eq!(
        h.effects,
        [Effect::Announce {
            text: NOT_SENT.into(),
            urgent: false,
            connection: false
        }],
        "politely, once"
    );
    // Deleted: gone, never sent.
    assert_eq!(
        h.handle(Intent::DiscardMessage { local: unknown }),
        Outcome::Done
    );
    assert!(h.messages().outgoing(elsewhere).next().is_none());
}

/// Sample mode has no account: you are the mock's person, so a send goes,
/// by them.
#[test]
fn sample_mode_sends_as_the_mock_s_person() {
    let mut h = sample_connected();
    let (team, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    h.wait(20);
    let local = posted_as(send(&mut h, team, general, "hi"));
    assert_eq!(
        h.messages().outgoing_message(local).map(|o| o.author),
        Some(kizuna_client_core::mock::ME_ID)
    );
    h.wait(20);
    let last = h
        .messages()
        .get(general)
        .last()
        .map(|m| (m.author_id, m.text().map(str::to_owned)));
    assert_eq!(
        last,
        Some((kizuna_client_core::mock::ME_ID, Some("hi".to_owned())))
    );
}

/// Live with nobody signed in (no account, no welcomed person): a send has
/// no author, so it is refused here, never sent with an empty one.
#[test]
fn live_with_nobody_signed_in_refuses_to_send() {
    let (mut h, wire) = Wire::live(MockBackend::connected(), None);
    let (team, general, _) = team_with_channels(&mut h);
    assert_eq!(
        send(&mut h, team, general, "hi"),
        Outcome::Refused(Refusal::NotSignedIn)
    );
    assert_eq!(sends(&wire), 0, "nothing sent");
    assert!(h.messages().outgoing(general).next().is_none());
}

/// C17: a send whose answer was lost (`UNAVAILABLE`) goes again by
/// itself, under its command id, so with the same idempotency key: the
/// server (here the mock, which keeps each send by id) answers with the
/// message it did commit: shown once, never posted twice, never failed.
/// (Its answer comes after the policy's first wait, 1 s, before the gap
/// its head shows is filled; losing more is the next test's.)
#[test]
fn a_lost_answer_is_sent_again_by_itself_with_the_same_key() {
    let (mut h, wire) = signed_in_live();
    let (team, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    h.wait(20);

    let local = posted_as(send(&mut h, team, general, "once"));
    let command = wire.last_id().unwrap();
    wire.lose(command, 1);
    h.wait(20);
    assert_eq!(delivery(&h, local), Some(Delivery::Sending), "held");
    assert!(texts(&h, general).is_empty(), "nothing heard back");
    h.wait(1_000);
    assert_eq!(wire.resent(), [command]);
    h.wait(20);
    assert_eq!(delivery(&h, local), None, "the message now");
    assert_eq!(texts(&h, general), [(1, "once".to_owned())]);
    assert!(h.said() != Some(NOT_SENT), "never said it failed");
}

/// O1 and O7: a send whose every answer was lost (on its first try and on
/// each of the policy's retries) is known by its own message. Its answer
/// never comes, but the channel's head does, and the fill of the gap it
/// shows brings the message with the send's idempotency key on it (the
/// server's copy for whoever sent it): the send lands then, shown once,
/// never "Not sent", nothing to Retry, settled as if answered: the policy
/// never sends it again, and the next send to the channel goes at once.
/// (Retry by hand under the same key: `sending.rs`'s scripted tests and
/// the lost answer above.)
#[test]
fn a_send_whose_every_answer_was_lost_shows_once() {
    let (mut h, wire) = signed_in_live();
    let (team, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    h.wait(20);

    h.forget();
    let local = posted_as(send(&mut h, team, general, "once"));
    let command = wire.last_id().unwrap();
    let tries = usize::try_from(kizuna_client_engine::retry::RETRIES).unwrap() + 1;
    wire.lose(command, tries);
    h.wait(20);
    assert_eq!(delivery(&h, local), Some(Delivery::Sending), "held");
    assert!(texts(&h, general).is_empty(), "nothing heard back");
    // The gap waits its grace, then is filled: the message, with its key.
    h.wait(u64::try_from(kizuna_client_engine::GAP_GRACE.as_millis()).unwrap() + 400);
    assert_eq!(delivery(&h, local), None, "the message now");
    assert_eq!(texts(&h, general), [(1, "once".to_owned())]);
    let id = h.messages().get(general)[0].id;
    let sent = Notice::Sent {
        channel: general,
        local,
        id,
    };
    assert!(h.notices.contains(&sent));
    assert_eq!(wire.resent(), [command], "once, under its key, before");

    // Settled: the next send to the channel goes at once, nothing held
    // behind the policy's retries of the first.
    let went = sends(&wire);
    posted_as(send(&mut h, team, general, "next"));
    assert_eq!(sends(&wire), went + 1, "at once");
    h.wait(20);
    assert_eq!(
        texts(&h, general),
        [(1, "once".to_owned()), (2, "next".to_owned())],
        "the first posted once"
    );

    h.wait(10_000);
    assert_eq!(wire.resent(), [command], "never sent again");
    assert!(h.replied(command).is_none(), "nor answered to anyone");
    assert_eq!(delivery(&h, local), None);
    assert_eq!(
        h.notices.iter().filter(|n| **n == sent).count(),
        1,
        "landed once"
    );
    assert!(
        !h.all_said().iter().any(|(said, _)| said == NOT_SENT),
        "never said it failed"
    );
    assert_eq!(
        h.handle(Intent::RetryMessage { local }),
        Outcome::Unchanged,
        "nothing to Retry"
    );
}

/// Slice 6.3: written while not connected, your message shows queued, and
/// sending once the connection is back.
#[test]
fn a_send_waits_queued_while_offline() {
    let (mut h, _) = signed_in_live();
    let (team, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    h.wait(20);
    h.handle(Intent::Simulate {
        simulation: Simulation::Network(Network::Offline),
    });
    let local = posted_as(send(&mut h, team, general, "later"));
    assert_eq!(delivery(&h, local), Some(Delivery::Queued));
    h.handle(Intent::Simulate {
        simulation: Simulation::Network(Network::Normal),
    });
    h.wait(2_000);
    assert_eq!(delivery(&h, local), None);
    assert_eq!(texts(&h, general), [(1, "later".to_owned())]);
}
