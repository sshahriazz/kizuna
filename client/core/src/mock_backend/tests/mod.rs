//! The mock's tests: shared helpers and the connection's.

use std::time::Duration;

use crate::time::Moment;

use super::{
    BASE_RTT, CONNECT, HIGH_LATENCY, MockBackend, Network, RATE_LIMIT_FOR, SEND_BURST, Simulation,
};
use crate::backend::{
    ApiError, Backend, BackendError, CategoryId, ChannelId, ChannelKind, Command, CommandId,
    ConversationCommand, ConversationReply, DirectoryCommand, DirectoryReply, ErrorCode, Event, Id,
    MessagingCommand, MessagingReply, Reply, Status, Workspace, WorkspaceChannels, WorkspaceId,
    WorkspaceKind,
};

mod access;
mod channels;
mod clock;
mod compliance;
mod conversation;
mod directory;
mod discover;
mod formatted;
mod keeping;
mod media;
mod members;
mod message_changes;
mod messaging;
mod people;
mod readstate;
mod sending;
mod sessions;
mod talk;

/// The id of someone else's workspace (made by the test, not the mock):
/// UUID-shaped literals, distinct from the ids the mock's seeded generator
/// draws (`the_same_calls_give_the_same_ids` checks).
fn foreign_id<T>(n: u32) -> Id<T> {
    let n = u128::from(n);
    Id::from_u128((n << 96) | 0x0000_7000_8000_0000_0000_0000 | n)
}

/// #general of a team made for the test.
fn general(b: &mut MockBackend) -> ChannelId {
    let w = make(b, "Acme", WorkspaceKind::Team);
    fetch(b, w.id)
        .channel_named("general")
        .map(|c| c.id)
        .expect("#general")
}

/// The replies among `events`.
fn replies_among(events: Vec<Event>) -> Vec<Event> {
    events
        .into_iter()
        .filter(|e| matches!(e, Event::Reply(..)))
        .collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn it_connects_then_answers_after_a_round_trip() {
    let t = Moment::ZERO;
    let mut b = MockBackend::new(t);
    assert_eq!(b.status(), Status::Connecting);
    assert_eq!(b.next_wake(), Some(t + CONNECT));
    assert_eq!(
        b.poll(t + CONNECT),
        [Event::Status(Status::Connected { rtt: BASE_RTT })]
    );
    let at = t + CONNECT;
    let id = b.send(Command::Ping, at);
    assert!(b.poll(at).is_empty(), "not yet");
    assert_eq!(b.next_wake(), Some(at + BASE_RTT));
    assert_eq!(b.poll(at + BASE_RTT), [Event::Reply(id, Ok(Reply::Pong))]);
    assert_eq!(b.next_wake(), None, "nothing pending");
}

#[test]
fn offline_commands_wait_and_go_out_in_order_when_back() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    assert!(b.simulate(Simulation::Network(Network::Offline), t));
    assert_eq!(b.poll(t), [Event::Status(Status::Offline)]);
    let first = b.send(Command::Ping, t);
    let second = b.send(Command::Ping, t);
    assert_eq!(b.poll(t), [Event::Queued(first), Event::Queued(second)]);
    assert_eq!(b.queued(), 2);
    assert_eq!(b.next_wake(), None, "offline: nothing until it's back");

    b.simulate(Simulation::Network(Network::Normal), t);
    assert_eq!(b.poll(t), [Event::Status(Status::Connecting)]);
    let up = t + CONNECT;
    assert_eq!(
        b.poll(up),
        [Event::Status(Status::Connected { rtt: BASE_RTT })]
    );
    assert_eq!(
        b.poll(up + BASE_RTT),
        [
            Event::Reply(first, Ok(Reply::Pong)),
            Event::Reply(second, Ok(Reply::Pong)),
        ]
    );
}

#[test]
fn high_latency_slows_answers_and_shows_in_the_round_trip() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    b.simulate(Simulation::Network(Network::HighLatency), t);
    assert_eq!(
        b.poll(t),
        [Event::Status(Status::Connected { rtt: HIGH_LATENCY })]
    );
    let id = b.send(Command::Ping, t);
    assert!(b.poll(t + ms(1000)).is_empty());
    assert_eq!(
        b.poll(t + HIGH_LATENCY),
        [Event::Reply(id, Ok(Reply::Pong))]
    );
}

#[test]
fn flaky_fails_every_third_command() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    b.simulate(Simulation::Network(Network::Flaky), t);
    let ids: Vec<_> = (0..6).map(|_| b.send(Command::Ping, t)).collect();
    let failed: Vec<CommandId> = b
        .poll(t + BASE_RTT)
        .into_iter()
        .filter_map(|e| match e {
            Event::Reply(id, Err(_)) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(failed, [ids[2], ids[5]]);
}

#[test]
fn a_restart_backs_off_then_reconnects_and_resends() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let id = b.send(Command::Ping, t);
    b.simulate(Simulation::RestartServer, t);
    assert_eq!(
        b.poll(t),
        [Event::Status(Status::Reconnecting {
            attempt: 1,
            retry_at: t + ms(1000)
        })]
    );
    // 1 s: still down (connecting, as live says when a wait ends); try
    // again 2 s later.
    assert_eq!(
        b.poll(t + ms(1000)),
        [
            Event::Status(Status::Connecting),
            Event::Status(Status::Reconnecting {
                attempt: 2,
                retry_at: t + ms(3000)
            })
        ]
    );
    // 3 s: up (it was down 2.5 s); what was in flight is sent again.
    assert_eq!(
        b.poll(t + ms(3000)),
        [
            Event::Status(Status::Connecting),
            Event::Status(Status::Connected { rtt: BASE_RTT })
        ]
    );
    assert_eq!(
        b.poll(t + ms(3000) + BASE_RTT),
        [Event::Reply(id, Ok(Reply::Pong))],
        "answered once"
    );
}

#[test]
fn posts_past_the_send_limit_are_refused_with_a_wait() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let general = general(&mut b);
    let ids: Vec<_> = (0..=SEND_BURST)
        .map(|i| b.send(say(general, &i.to_string()), t))
        .collect();
    let replies = b.poll(t + BASE_RTT);
    let limited: Vec<_> = replies
        .iter()
        .filter_map(|e| match e {
            Event::Reply(id, Err(BackendError::Api(e))) if e.code == ErrorCode::RateLimited => {
                Some((*id, e.retry_after))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        limited,
        [(ids[SEND_BURST as usize], Some(ms(200)))],
        "the 11th waits 200 ms"
    );
    // 200 ms later one more goes through.
    let later = t + ms(200);
    let id = b.send(say(general, "later"), later);
    assert!(matches!(
        replies_among(b.poll(later + BASE_RTT)).as_slice(),
        [Event::Reply(got, Ok(Reply::Messaging(MessagingReply::MessageSent { seq: 11, .. })))]
            if *got == id
    ));
    // Pings are never limited by posts.
    let ping = b.send(Command::Ping, later);
    assert_eq!(
        b.poll(later + BASE_RTT),
        [Event::Reply(ping, Ok(Reply::Pong))]
    );
}

#[test]
fn hitting_the_rate_limit_refuses_posts_for_a_while() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let general = general(&mut b);
    assert!(b.simulate(Simulation::RateLimit, t));
    let id = b.send(say(general, "too soon"), t);
    assert_eq!(
        answered(b.poll(t + BASE_RTT)),
        [Event::Reply(
            id,
            Err(BackendError::Api(
                ApiError::new(ErrorCode::RateLimited, "Slow down").with_retry_after(RATE_LIMIT_FOR)
            ))
        )]
    );
    let after = t + RATE_LIMIT_FOR;
    let id = b.send(say(general, "fine now"), after);
    assert!(
        matches!(replies_among(b.poll(after + BASE_RTT))[..], [Event::Reply(i, Ok(_))] if i == id)
    );
}

#[test]
fn backoff_doubles_up_to_the_cap() {
    let waits: Vec<u64> = (1..=8).map(|a| MockBackend::backoff(a).as_secs()).collect();
    assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30, 30]);
}

/// Sends `command` and returns its answer (pushes it caused, such as a
/// sent message's new channel head, are passed over).
fn answer(b: &mut MockBackend, command: Command) -> Result<Reply, BackendError> {
    let t = Moment::ZERO;
    let id = b.send(command, t);
    let mut events = answered(b.poll(t + BASE_RTT));
    let Some(at) = events
        .iter()
        .position(|e| matches!(e, Event::Reply(got, _) if *got == id))
    else {
        panic!("an answer, got {events:?}")
    };
    let Event::Reply(_, result) = events.swap_remove(at) else {
        panic!("the answer is a reply")
    };
    result
}

/// `events`, each server error checked for its error id (the server
/// sends one with every error) and then without it, to compare.
fn answered(events: Vec<Event>) -> Vec<Event> {
    events
        .into_iter()
        .map(|e| match e {
            Event::Reply(id, Err(BackendError::Api(mut e))) => {
                let error_id = e.error_id.take().expect("an error id");
                assert_eq!(error_id.len(), 32, "{error_id}");
                Event::Reply(id, Err(BackendError::Api(e)))
            }
            other => other,
        })
        .collect()
}

fn make(b: &mut MockBackend, name: &str, kind: WorkspaceKind) -> Workspace {
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))) = answer(
        b,
        Command::Directory(DirectoryCommand::CreateWorkspace {
            name: name.into(),
            kind,
        }),
    ) else {
        panic!("made")
    };
    w
}

fn fetch(b: &mut MockBackend, workspace: WorkspaceId) -> WorkspaceChannels {
    let Ok(Reply::Conversation(ConversationReply::Channels(list))) = answer(
        b,
        Command::Conversation(ConversationCommand::FetchChannels { workspace }),
    ) else {
        panic!("the channels")
    };
    list
}

fn names(list: &WorkspaceChannels) -> Vec<&str> {
    list.channels.iter().map(|c| c.name.as_str()).collect()
}

/// An uncategorised channel of `kind`.
fn with(
    workspace: WorkspaceId,
    name: &str,
    kind: ChannelKind,
    private: bool,
    topic: &str,
) -> Command {
    Command::Conversation(ConversationCommand::CreateChannel {
        workspace,
        name: name.into(),
        kind,
        category: None,
        private,
        topic: topic.into(),
        members: Vec::new(),
    })
}

fn text(workspace: WorkspaceId, name: &str, category: Option<CategoryId>) -> Command {
    Command::Conversation(ConversationCommand::CreateChannel {
        workspace,
        name: name.into(),
        kind: ChannelKind::Text,
        category,
        private: false,
        topic: String::new(),
        members: Vec::new(),
    })
}

/// The server's refusal: `code`, in its words.
fn refused(code: ErrorCode, why: &str) -> Result<Reply, BackendError> {
    Err(BackendError::Api(ApiError::new(code, why)))
}
/// `command`'s answer, a round trip after it is sent at `t`.
fn ask(b: &mut MockBackend, command: impl Into<Command>, t: Moment) -> Result<Reply, BackendError> {
    let id = b.send(command.into(), t);
    let events = answered(b.poll(t + BASE_RTT));
    for event in events {
        if let Event::Reply(got, result) = event
            && got == id
        {
            return result;
        }
    }
    panic!("no answer to {id:?}")
}

/// Everything that arrives for `command` within a round trip.
fn exchange(b: &mut MockBackend, command: Command) -> (CommandId, Vec<Event>) {
    let t = Moment::ZERO;
    let id = b.send(command, t);
    (id, b.poll(t + BASE_RTT))
}

fn say(channel: ChannelId, text: &str) -> Command {
    Command::Messaging(MessagingCommand::SendMessage {
        channel,
        text: text.into(),
        options: crate::backend::SendOptions::default(),
    })
}
