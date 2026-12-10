//! Resume and resync on the simulation (O1), end to end: the network goes
//! for 5 seconds mid-conversation, a send of yours on its way when it
//! goes (its answer lost with the connection), while someone posts and
//! you send again; back, the session resumes (what was missed replayed,
//! nothing fetched again) or, after a server restart, resyncs in one round
//! trip. Either way every message is there once, in order: counted where
//! events enter the engine, not after a store's dedupe; and the send cut
//! off reached the server twice, under its key, and was answered once.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use kizuna_client_core::backend::{
    CommandId, DirectoryCommand, DirectoryReply, MessageId, Network, Reply, Simulation,
    invite_defaults,
};
use kizuna_client_engine::SyncKind;

use super::*;

/// The mock as a server that keeps sessions (O1), Ada signed in: up and
/// welcomed.
fn resuming() -> (Host, Wire) {
    let mock = MockBackend::new(Moment::ZERO).with_session();
    let (mut h, wire) = Wire::live(mock, Some(account()));
    h.wait(400);
    assert!(h.status().is_connected());
    assert_eq!(h.last_sync(), None, "a first connection isn't a blip");
    (h, wire)
}

/// A team with #general open, a message of yours in it, and an invite
/// link to it: (team, #general, the link's code).
fn conversation(h: &mut Host) -> (WorkspaceId, ChannelId, String) {
    let (team, general, _) = team_with_channels(h);
    open(h, general);
    h.wait(50);
    let (expires_in_s, max_uses) = invite_defaults(WorkspaceKind::Team);
    let invited = h.ask(Intent::CreateInvite {
        workspace: team,
        expires_in_s,
        max_uses,
    });
    h.wait(50);
    let code = match h.replied(invited) {
        Some(Ok(Reply::Directory(DirectoryReply::Invite(i)))) => i.code.clone(),
        other => panic!("an invite: {other:?}"),
    };
    send(h, team, general, "before");
    h.wait(50);
    (team, general, code)
}

/// "cut off" sent now: the server runs it at once, its answer a round
/// trip later (the cut comes first). Its command id.
fn cut_off(h: &mut Host, wire: &Wire, team: WorkspaceId, general: ChannelId) -> CommandId {
    send(h, team, general, "cut off");
    wire.last_id().expect("sent")
}

/// The 5 seconds of a cut that just began: a second in, someone mentions
/// you in #general (the server's hook) and you send "during" (it waits).
fn meanwhile(h: &mut Host, wire: &Wire, team: WorkspaceId, general: ChannelId, code: &str) {
    h.wait(1_000);
    let code = code.to_owned();
    wire.meanwhile(move |mock| {
        assert!(
            mock.someone_mentions_me(&code, general).is_some(),
            "mentioned"
        );
    });
    h.poll();
    send(h, team, general, "during");
    h.wait(4_000);
}

/// How many times command `id` reached the server.
fn arrivals(h: &mut Host, wire: &Wire, id: CommandId) -> u32 {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    wire.meanwhile(move |mock| seen.set(mock.arrivals(id)));
    h.poll();
    count.get()
}

/// #general's texts, in order: every seq once, with no hole.
fn whole(h: &Host, general: ChannelId) -> Vec<String> {
    let all = texts(h, general);
    let seqs: Vec<u64> = all.iter().map(|(seq, _)| *seq).collect();
    let first = seqs.first().copied().unwrap_or(1);
    let run: Vec<u64> = (first..).take(seqs.len()).collect();
    assert_eq!(seqs, run, "in order, none twice, no hole: {all:?}");
    all.into_iter().map(|(_, text)| text).collect()
}

/// What entered the engine: no message pushed twice, no command answered
/// twice; how many answers `cut` got.
fn entered_once(wire: &Wire, cut: CommandId) -> usize {
    let heard = wire.heard();
    let posted: Vec<MessageId> = heard
        .iter()
        .filter_map(|e| match e {
            Event::Pushed(Push::MessagePosted(m, _)) => Some(m.id),
            _ => None,
        })
        .collect();
    let distinct: HashSet<&MessageId> = posted.iter().collect();
    assert_eq!(distinct.len(), posted.len(), "a message pushed twice");
    let answered: Vec<CommandId> = heard
        .iter()
        .filter_map(|e| match e {
            Event::Reply(id, _) => Some(*id),
            _ => None,
        })
        .collect();
    let distinct: HashSet<&CommandId> = answered.iter().collect();
    assert_eq!(distinct.len(), answered.len(), "a command answered twice");
    answered.iter().filter(|id| **id == cut).count()
}

/// Nothing lost or doubled: yours before, cut off and during the cut, and
/// the mention made during it, each once; the one cut off went twice
/// over the wire (its answer lost), answered once; all delivered.
fn each_once(h: &mut Host, wire: &Wire, general: ChannelId, cut: CommandId) {
    let texts = whole(h, general);
    let once = |text: &str| texts.iter().filter(|t| t.as_str() == text).count();
    for text in ["before", "cut off", "during"] {
        assert_eq!(once(text), 1, "{text}: {texts:?}");
    }
    let mentions = texts
        .iter()
        .filter(|t| t.starts_with("Over to you"))
        .count();
    assert_eq!(mentions, 1, "{texts:?}");
    assert_eq!(entered_once(wire, cut), 1, "the one cut off, answered once");
    assert_eq!(arrivals(h, wire, cut), 2, "it came again, under its key");
    assert!(!h.messages().sending_to(general), "delivered");
}

/// Whether `command` fetches something the app held before the cut.
fn fetches_again(command: &Command) -> bool {
    matches!(
        command,
        Command::Messaging(
            MessagingCommand::FetchChannelDeltas { .. } | MessagingCommand::FetchHistory { .. }
        ) | Command::Directory(DirectoryCommand::FetchMyWorkspaces)
    )
}

#[test]
fn a_five_second_cut_resumes_and_loses_nothing() {
    let (mut h, wire) = resuming();
    let (team, general, code) = conversation(&mut h);
    let before = wire.sent().len();

    let cut = cut_off(&mut h, &wire, team, general);
    h.handle(Intent::Simulate {
        simulation: Simulation::Network(Network::Offline),
    });
    meanwhile(&mut h, &wire, team, general, &code);
    h.handle(Intent::Simulate {
        simulation: Simulation::Network(Network::Normal),
    });
    h.wait(1_000);

    assert!(h.status().is_connected());
    assert_eq!(h.last_sync(), Some(SyncKind::Resumed));
    each_once(&mut h, &wire, general, cut);
    // The mention came once, replayed.
    let mention = wire
        .heard()
        .iter()
        .filter(|e| {
            matches!(e, Event::Pushed(Push::MessagePosted(m, _))
                if m.text().is_some_and(|t| t.starts_with("Over to you")))
        })
        .count();
    assert_eq!(mention, 1);
    let after = wire.sent();
    let again: Vec<&Command> = after
        .get(before..)
        .unwrap_or_default()
        .iter()
        .filter(|c| fetches_again(c))
        .collect();
    assert!(again.is_empty(), "replayed, not fetched: {again:?}");
}

#[test]
fn a_server_restart_resyncs_in_one_round_trip_and_loses_nothing() {
    let (mut h, wire) = resuming();
    let (team, general, code) = conversation(&mut h);
    let before = wire.sent().len();

    // Back after its 2.5 s and the backoff (at 3 s): within the 5.
    let cut = cut_off(&mut h, &wire, team, general);
    h.handle(Intent::Simulate {
        simulation: Simulation::RestartServer,
    });
    meanwhile(&mut h, &wire, team, general, &code);
    h.wait(1_000);

    assert!(h.status().is_connected());
    assert_eq!(h.last_sync(), Some(SyncKind::Resynced));
    each_once(&mut h, &wire, general, cut);
    let after = wire.sent();
    let after = after.get(before..).unwrap_or_default();
    let resyncs = after
        .iter()
        .filter(|c| match c {
            Command::Messaging(MessagingCommand::FetchChannelDeltas { cursors }) => cursors
                .iter()
                .any(|cursor| cursor.channel == general && cursor.open),
            _ => false,
        })
        .count();
    assert_eq!(resyncs, 1, "one round trip");
    let paged = after.iter().any(|c| match c {
        Command::Messaging(MessagingCommand::FetchHistory { channel, .. }) => *channel == general,
        _ => false,
    });
    assert!(!paged, "no pages");
}
