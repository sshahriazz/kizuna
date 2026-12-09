//! End to end on the simulation (`MockBackend`), driven only by the
//! wakes the engine hands back: a command sent while connecting waits,
//! goes out on connecting, and its reply arrives.

use kizuna_client_core::backend::{DirectoryReply, MockBackend, Reply};

use super::*;
use crate::{Intent, Notice, Outcome, Topic};

#[test]
fn a_command_sent_while_connecting_is_answered_once_connected() {
    let mut e = Engine::new(Box::new(MockBackend::new(Moment::ZERO)), Mode::Sample);
    assert_eq!(e.status(), Status::Connecting);
    let Outcome::Sent(asked) = e.handle(
        Intent::FetchInvites {
            workspace: Id::from_u128(7),
        },
        Moment::ZERO,
    ) else {
        panic!("sent")
    };
    let update = e.poll(Moment::ZERO);
    assert_eq!(update.topics, [Topic::Outbox]);
    assert_eq!(e.waiting(), 1, "waits for the connection");

    // Follow the wakes, as a host's timer would.
    let mut now = Moment::ZERO;
    let mut seen = Vec::new();
    let mut replied = None;
    for _ in 0..10 {
        let Some(wake) = e.next_wake() else { break };
        assert!(wake >= now, "wakes never go back");
        now = wake;
        let update = e.poll(now);
        seen.extend(update.topics);
        for notice in update.notices {
            if let Notice::Replied(id, result) = notice {
                replied = Some((id, result));
            }
        }
        if replied.is_some() {
            break;
        }
    }
    let none = Reply::Directory(DirectoryReply::Invites(Vec::new()));
    assert_eq!(replied, Some((asked, Ok(none))));
    assert!(e.status().is_connected());
    assert!(seen.contains(&Topic::Connection) && seen.contains(&Topic::Outbox));
    assert!(
        seen.iter()
            .all(|t| matches!(t, Topic::Connection | Topic::Outbox)),
        "a list of invites changes nothing else: {seen:?}"
    );
    assert_eq!((e.waiting(), e.unanswered()), (0, 0));
}
