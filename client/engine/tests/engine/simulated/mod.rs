//! The simulation (`MockBackend`) end to end, as views use the engine
//! (C15 moved these from `kizuna-session`'s GPUI tests): intents through
//! a [`Host`] on the fake clock, the mock answering after its round trip,
//! live (with a [`Wire`] to slip events in) or in Sample mode.

mod connection;
mod directory;
mod history;
mod sending;

use kizuna_client_core::backend::{
    BackendError, ChannelId, Command, ErrorCode, HistoryAnchor, IdentityCommand, MessagingCommand,
    MockBackend, PersonId, Push, WorkspaceId, WorkspaceKind,
};
use kizuna_client_engine::{Intent, Mode};

use crate::support::*;

/// The simulation as the app starts it: connecting from the clock's
/// origin, nobody signed in (you are the mock's person).
fn sample() -> Host {
    Host::start(Box::new(MockBackend::new(Moment::ZERO)), Mode::Sample)
}

/// The simulation already connected (tests that don't care about
/// start-up).
fn sample_connected() -> Host {
    Host::start(Box::new(MockBackend::connected()), Mode::Sample)
}

/// The mock as a server, connected, Ada signed in.
fn signed_in_live() -> (Host, Wire) {
    Wire::live(MockBackend::connected(), Some(account()))
}

/// An id for `name`, the mock's way (stable per name): the mock names
/// those it knows ("mei": Mei Chen).
fn person(name: &str) -> PersonId {
    kizuna_client_core::mock::person_id(name)
}

/// The server's code and words in `e`, once checked for the error id the
/// server sends with every error.
fn coded(e: &BackendError) -> Option<(ErrorCode, String)> {
    let BackendError::Api(e) = e else {
        return None;
    };
    assert!(e.error_id.is_some(), "an error id: {e:?}");
    Some((e.code.known()?, e.message.clone()))
}

/// The workspace `name` made, once the server said.
fn made(h: &mut Host, name: &str, kind: WorkspaceKind) -> WorkspaceId {
    let asked = h.ask(Intent::CreateWorkspace {
        name: name.into(),
        kind,
    });
    h.wait(20);
    match h.replied(asked) {
        Some(Ok(kizuna_client_core::backend::Reply::Directory(
            kizuna_client_core::backend::DirectoryReply::WorkspaceCreated(w),
        ))) => w.id,
        other => panic!("not made: {other:?}"),
    }
}

/// A team made and its channels loaded: (team, #general, #random).
fn team_with_channels(h: &mut Host) -> (WorkspaceId, ChannelId, ChannelId) {
    let team = made(h, "Acme", WorkspaceKind::Team);
    h.handle(Intent::FetchChannels { workspace: team });
    h.wait(20);
    let list = h.channels().get(team).unwrap();
    let general = list.channel_named("general").unwrap().id;
    let random = list.channel_named("random").unwrap().id;
    (team, general, random)
}

/// `workspace`'s channel names, in order.
fn channel_names(h: &Host, workspace: WorkspaceId) -> Vec<String> {
    h.channels()
        .get(workspace)
        .map(|l| l.channels.iter().map(|c| c.name.clone()).collect())
        .unwrap_or_default()
}

/// Sends `text` to `channel` of `workspace` (written at a fixed wall time).
fn send(
    h: &mut Host,
    workspace: WorkspaceId,
    channel: ChannelId,
    text: &str,
) -> kizuna_client_engine::Outcome {
    h.handle(Intent::SendMessage {
        workspace,
        channel,
        text: text.into(),
        written_at_ms: 1,
    })
}

/// `channel` shows.
fn open(h: &mut Host, channel: ChannelId) -> kizuna_client_engine::Outcome {
    h.handle(Intent::OpenChannel { channel })
}

/// `channel`'s messages: (seq, text).
fn texts(h: &Host, channel: ChannelId) -> Vec<(u64, String)> {
    h.messages()
        .get(channel)
        .iter()
        .map(|m| (m.seq, m.text().unwrap_or("(joined)").to_owned()))
        .collect()
}

/// `channel`'s window: (first seq, last seq, how many).
fn loaded(h: &Host, channel: ChannelId) -> (u64, u64, usize) {
    let all = h.messages().get(channel);
    (
        all.first().map_or(0, |m| m.seq),
        all.last().map_or(0, |m| m.seq),
        all.len(),
    )
}

/// Message `id` (as a number) posted live to `channel` by `author`.
fn posted(channel: ChannelId, id: u128, seq: u64, author: &str, text: &str) -> Event {
    Event::Pushed(Push::MessagePosted(ChatMessage {
        channel_id: channel,
        id: Id::from_u128(id),
        seq,
        author_id: person(author),
        kind: MessageKind::Text(text.into()),
        created_at_ms: 1,
    }))
}

/// The channel sets subscribed to, in order.
fn subscribes(wire: &Wire) -> Vec<Vec<ChannelId>> {
    wire.sent()
        .into_iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::SubscribeChannels { channels }) => Some(channels),
            _ => None,
        })
        .collect()
}

/// The history pages asked for, by anchor.
fn history_asked(wire: &Wire) -> Vec<HistoryAnchor> {
    wire.sent()
        .into_iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => Some(anchor),
            _ => None,
        })
        .collect()
}

/// The profile requests, by whom they asked for.
fn profiles_asked(wire: &Wire) -> Vec<Vec<PersonId>> {
    wire.sent()
        .into_iter()
        .filter_map(|c| match c {
            Command::Identity(IdentityCommand::FetchProfiles { ids }) => Some(ids),
            _ => None,
        })
        .collect()
}
