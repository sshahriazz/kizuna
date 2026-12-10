//! Revisions only grow, and only for the topics an update names.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{ApiError, ErrorCode, Push, WorkspaceId};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent, Intent, Revision, Topic};

use crate::support::*;

/// Every topic the steps below touch.
fn all() -> Vec<Topic> {
    let team: WorkspaceId = id("team");
    vec![
        Topic::Connection,
        Topic::SlowDown,
        Topic::Outbox,
        Topic::Account,
        Topic::People,
        Topic::Workspaces,
        Topic::Channels(team),
        Topic::Subscriptions,
        Topic::Messages(ch("general")),
        Topic::Head(ch("random")),
        Topic::Sessions,
        Topic::Preferences,
        Topic::Presence,
        Topic::Layout,
        Topic::Invitations,
    ]
}

fn revisions(e: &Engine) -> BTreeMap<Topic, Revision> {
    all().into_iter().map(|t| (t, e.revision(t))).collect()
}

/// Does `act` (intents, events queued) and polls: the topics the update
/// names grew, the others stayed where they were.
fn step(e: &mut Engine, now: Moment, act: impl FnOnce(&mut Engine)) -> Vec<Topic> {
    let before = revisions(e);
    act(e);
    let update = e.poll(now);
    let after = revisions(e);
    for topic in all() {
        if update.topics.contains(&topic) {
            assert!(after[&topic] > before[&topic], "{topic:?} named, not grown");
        } else {
            assert_eq!(after[&topic], before[&topic], "{topic:?} not named, moved");
        }
    }
    let mut unique = update.topics.clone();
    unique.dedup();
    assert_eq!(unique, update.topics, "each once");
    assert!(update.topics.is_sorted(), "in order");
    update.topics
}

#[test]
fn everything_starts_at_zero() {
    let (e, _) = signed_in();
    assert!(revisions(&e).values().all(|r| *r == Revision::ZERO));
}

fn open(e: &mut Engine) {
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
}

#[test]
fn revisions_only_grow_and_only_for_the_topics_named() {
    let (mut e, script) = signed_in();
    assert!(!step(&mut e, at(1), open).is_empty());
    step(&mut e, at(2), |e| {
        e.handle(
            Intent::FetchChannels {
                workspace: id("team"),
            },
            at(2),
        );
    });
    let fetch = script.take_sent().last().map(|(id, _)| *id).unwrap();
    step(&mut e, at(3), |_| {
        script.say(Event::Reply(
            fetch,
            Err(ApiError::new(ErrorCode::NotFound, "down").into()),
        ));
    });
    step(&mut e, at(4), |_| {
        script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("random", 1))));
    });
    step(&mut e, at(4), |e| {
        e.handle(Intent::FetchSessions, at(4));
    });
    step(&mut e, at(4), |e| {
        e.handle(
            Intent::Identity(IdentityIntent::WatchPresence {
                people: vec![id("mei")],
            }),
            at(4),
        );
    });
    step(&mut e, at(4), |e| {
        e.handle(Intent::Directory(DirectoryIntent::FetchMyInvites), at(4));
    });
    // Nothing happens: nothing moves.
    assert!(step(&mut e, at(5), |_| {}).is_empty());

    // Signing out forgets the channel's window; opening it again makes a
    // new one, and its revision still continues above the old.
    let forgotten = e.revision(Topic::Messages(ch("general")));
    step(&mut e, at(6), |e| {
        e.handle(Intent::SignOut, at(6));
    });
    let cleared = e.revision(Topic::Messages(ch("general")));
    assert!(cleared > forgotten);
    step(&mut e, at(7), open);
    assert!(e.revision(Topic::Messages(ch("general"))) > cleared);
}
