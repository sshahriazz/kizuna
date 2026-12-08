//! The schedule as presence, by the clock (split from
//! `presence_schedule.rs`): windows handed in as the database lays them
//! out, at chosen times.

use std::net::IpAddr;

use kizuna_contract_identity::presence::SetPresence;

use super::super::super::registry::{Caller, Registered, Signals};
use super::super::{Presence, PresenceState, Sessions, contract};
use super::*;
use prost::Message as _;

fn open(sessions: &Sessions, principal: Uuid) -> (Registered, Signals) {
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let caller = Caller {
        principal,
        session: Uuid::now_v7(),
    };
    sessions.register(ip, "0.1.0", "macos", Some(caller))
}

/// What `signals` heard, as (state, until).
fn heard(signals: &mut Signals) -> Vec<(PresenceState, i64)> {
    let mut out = Vec::new();
    while let Ok(s) = signals.events.try_recv() {
        let p = contract::Presence::decode(&s.push.payload[..]).unwrap();
        out.push((p.state(), p.dnd_until_ms));
    }
    out
}

/// `who`'s window, from `starts_ms` to `ends_ms`.
fn theirs(who: Uuid, starts_ms: i64, ends_ms: i64) -> HashMap<Uuid, Window> {
    HashMap::from([(who, Window { starts_ms, ends_ms })])
}

/// Before a window: as chosen, its start kept as the edge; inside: do not
/// disturb until its end, told to watchers, the end kept; after: as
/// chosen again (idle stays idle). A do not disturb chosen by the person
/// is never overwritten nor ended by the schedule. Always on: until
/// changed, no edge. No schedule, or not connected here: no edge.
#[test]
fn the_schedule_flips_presence_at_its_edges() {
    let sessions = Sessions::default();
    let presence = Presence::new(sessions.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (ada_mac, _ada_hears) = open(&sessions, ada);
    let (bo_mac, mut bo_hears) = open(&sessions, bo);
    presence.connections_changed(ada);
    presence.connections_changed(bo);
    let _ = presence.watch(bo_mac.id(), bo, &[ada]);
    let mut edges = Edges::new(presence.clone());
    let monday = theirs(ada, 1_000, 5_000);

    edges.apply(&[ada], &monday, 500);
    assert!(heard(&mut bo_hears).is_empty(), "not yet");
    assert_eq!(edges.earliest(), Some(1_000));
    assert!(edges.due(999).is_empty());
    assert_eq!(edges.due(1_000), [ada]);

    edges.apply(&[ada], &monday, 1_000);
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Dnd, 5_000)]);
    assert_eq!(edges.earliest(), Some(5_000));
    assert!(
        !presence.in_dnd(ada),
        "alerts are the schedule's, not presence's"
    );

    // Ada chooses do not disturb herself: hers shows, and stays when the
    // window ends.
    let dnd = SetPresence {
        state: PresenceState::Dnd.into(),
        dnd_until_ms: 0,
        ..SetPresence::default()
    };
    presence.set(ada, ada_mac.id(), &dnd).unwrap();
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Dnd, 0)]);
    let tuesday = theirs(ada, 10_000, 20_000);
    edges.apply(&[ada], &tuesday, 5_000);
    assert!(heard(&mut bo_hears).is_empty(), "her choice stays");
    assert_eq!(edges.earliest(), Some(10_000));

    // She goes idle; the next window shows, then idle again after it.
    let idle = SetPresence {
        state: PresenceState::Idle.into(),
        ..SetPresence::default()
    };
    presence.set(ada, ada_mac.id(), &idle).unwrap();
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Idle, 0)]);
    edges.apply(&[ada], &tuesday, 10_000);
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Dnd, 20_000)]);
    let next = theirs(ada, 30_000, 40_000);
    edges.apply(&[ada], &next, 20_000);
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Idle, 0)]);

    // Always on: until changed, nothing to wait for.
    let always = theirs(ada, i64::MIN, i64::MAX);
    edges.apply(&[ada], &always, 21_000);
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Dnd, 0)]);
    assert_eq!(edges.earliest(), None);
    // Turned off: as chosen.
    edges.apply(&[ada], &HashMap::new(), 22_000);
    assert_eq!(heard(&mut bo_hears), [(PresenceState::Idle, 0)]);

    // Someone not connected here: shown, but no edge kept.
    let cy = Uuid::now_v7();
    edges.apply(&[cy], &theirs(cy, 50_000, 60_000), 40_000);
    assert_eq!(edges.earliest(), None);
}
