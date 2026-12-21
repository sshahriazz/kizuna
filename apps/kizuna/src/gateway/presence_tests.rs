//! Presence's tests (split from `presence.rs`).

use std::net::IpAddr;

use kizuna_contract_identity::presence::SetPresence;

use super::super::registry::{Registered, Signals};
use super::*;

fn none_away() -> HashSet<Uuid> {
    HashSet::new()
}

#[test]
fn shown_follows_connections_choice_and_away() {
    let (mac, phone) = (Uuid::now_v7(), Uuid::now_v7());
    let t0 = Instant::now();
    let mut p = Person::default();
    let shown = |p: &mut Person, live: &[Uuid], away: &HashSet<Uuid>, at: Instant, ms| {
        let s = work_out(p, live, away, at, ms);
        p.shown = s;
        s.state
    };
    assert_eq!(
        shown(&mut p, &[], &none_away(), t0, 0),
        PresenceState::Offline
    );
    assert_eq!(
        shown(&mut p, &[mac, phone], &none_away(), t0, 0),
        PresenceState::Online
    );
    // Idle only when every open device is away.
    let away: HashSet<Uuid> = [mac].into();
    assert_eq!(
        shown(&mut p, &[mac, phone], &away, t0, 0),
        PresenceState::Online
    );
    let away: HashSet<Uuid> = [mac, phone].into();
    assert_eq!(
        shown(&mut p, &[mac, phone], &away, t0, 0),
        PresenceState::Idle
    );
    // A choice wins over away; do not disturb ends on time.
    p.choice = Choice::Dnd(1_000);
    let s = work_out(&mut p, &[mac], &none_away(), t0, 999);
    assert_eq!((s.state, s.dnd_until_ms), (PresenceState::Dnd, 1_000));
    p.shown = s;
    assert_eq!(
        shown(&mut p, &[mac], &none_away(), t0, 1_000),
        PresenceState::Online
    );
    assert_eq!(p.choice, Choice::Online);
    p.choice = Choice::Idle;
    assert_eq!(
        shown(&mut p, &[mac], &none_away(), t0, 0),
        PresenceState::Idle
    );
    // The last connection goes: as before for the grace period, then offline.
    assert_eq!(shown(&mut p, &[], &none_away(), t0, 0), PresenceState::Idle);
    let later = t0 + GRACE - Duration::from_millis(1);
    assert_eq!(
        shown(&mut p, &[], &none_away(), later, 0),
        PresenceState::Idle
    );
    assert_eq!(
        shown(&mut p, &[], &none_away(), t0 + GRACE, 0),
        PresenceState::Offline
    );
    // Back: the choice is still there.
    assert_eq!(
        shown(&mut p, &[phone], &none_away(), t0 + GRACE, 0),
        PresenceState::Idle
    );
}

#[test]
fn invisible_is_offline_to_others_only() {
    let mut p = Person {
        invisible: true,
        ..Person::default()
    };
    let s = work_out(&mut p, &[Uuid::now_v7()], &none_away(), Instant::now(), 0);
    assert_eq!((s.state, s.invisible), (PresenceState::Online, true));
    assert_eq!(s.public(), Shown::OFFLINE);
}

fn open(sessions: &Sessions, principal: Uuid) -> (Registered, Signals, Uuid) {
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let caller = super::super::registry::Caller {
        principal,
        session: Uuid::now_v7(),
    };
    let (reg, signals) = sessions.register(ip, "0.1.0", "macos", Some(caller));
    (reg, signals, principal)
}

/// The presence events queued for `signals`, as (whose, state, invisible).
fn heard(signals: &mut Signals) -> Vec<(Uuid, PresenceState, bool)> {
    let mut out = Vec::new();
    while let Ok(s) = signals.events.try_recv() {
        assert_eq!(s.push.kind, contract::PRESENCE_CHANGED);
        let p = contract::Presence::decode(&s.push.payload[..]).unwrap();
        out.push((
            Uuid::from_slice(&p.principal_id).unwrap(),
            p.state(),
            p.invisible,
        ));
    }
    out
}

fn set(presence: &Presence, who: Uuid, on: Uuid, asked: SetPresence) -> contract::Presence {
    presence.set(who, on, &asked).unwrap()
}

/// Do not disturb holds alerts (13.2) until changed or its time.
#[test]
fn do_not_disturb_is_known_until_it_ends() {
    let sessions = Sessions::default();
    let presence = Presence::new(sessions.clone());
    let ada = Uuid::now_v7();
    let (mac, _signals, _) = open(&sessions, ada);
    presence.connections_changed(ada);
    assert!(!presence.in_dnd(ada));
    let dnd = |until| SetPresence {
        state: PresenceState::Dnd.into(),
        dnd_until_ms: until,
        ..SetPresence::default()
    };
    set(&presence, ada, mac.id(), dnd(0));
    assert!(presence.in_dnd(ada), "until changed");
    set(&presence, ada, mac.id(), dnd(1));
    assert!(!presence.in_dnd(ada), "its time is past");
    set(&presence, ada, mac.id(), dnd(0));
    let online = SetPresence {
        state: PresenceState::Online.into(),
        ..SetPresence::default()
    };
    set(&presence, ada, mac.id(), online);
    assert!(!presence.in_dnd(ada), "changed");
    assert!(!presence.in_dnd(Uuid::now_v7()), "someone not here");
}

#[test]
fn watchers_hear_what_others_see_and_the_person_what_they_chose() {
    let sessions = Sessions::default();
    let presence = Presence::new(sessions.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (bo_mac, mut bo_hears, _) = open(&sessions, bo);
    presence.connections_changed(bo);
    assert!(heard(&mut bo_hears).is_empty(), "nothing unasked");

    // Bo watches Ada (and themselves) before she comes.
    let now = presence.watch(bo_mac.id(), bo, &[ada, bo]);
    let states: Vec<_> = now.presences.iter().map(|p| p.state()).collect();
    assert_eq!(states, [PresenceState::Offline, PresenceState::Online]);

    let (ada_mac, mut ada_hears, _) = open(&sessions, ada);
    let (ada_phone, mut ada_phone_hears, _) = open(&sessions, ada);
    // Both of Ada's devices watch Ada (their avatar's dot).
    let _ = presence.watch(ada_mac.id(), ada, &[ada]);
    let _ = presence.watch(ada_phone.id(), ada, &[ada]);
    presence.connections_changed(ada);
    assert_eq!(heard(&mut bo_hears), [(ada, PresenceState::Online, false)]);
    assert_eq!(heard(&mut ada_hears), [(ada, PresenceState::Online, false)]);
    assert_eq!(
        heard(&mut ada_phone_hears),
        [(ada, PresenceState::Online, false)]
    );

    // Away on one device: still online.
    let away = SetPresence {
        away: Some(true),
        ..SetPresence::default()
    };
    assert_eq!(
        set(&presence, ada, ada_mac.id(), away).state(),
        PresenceState::Online
    );
    assert!(heard(&mut bo_hears).is_empty());

    // Do not disturb: Bo and Ada's phone hear it; the Mac has the reply.
    let dnd = SetPresence {
        state: PresenceState::Dnd.into(),
        dnd_until_ms: i64::MAX,
        ..SetPresence::default()
    };
    assert_eq!(
        set(&presence, ada, ada_mac.id(), dnd).state(),
        PresenceState::Dnd
    );
    assert_eq!(heard(&mut bo_hears), [(ada, PresenceState::Dnd, false)]);
    assert_eq!(
        heard(&mut ada_phone_hears),
        [(ada, PresenceState::Dnd, false)]
    );
    assert!(heard(&mut ada_hears).is_empty());

    // Invisible: offline to Bo; Ada's phone sees do not disturb, invisible.
    let hide = SetPresence {
        invisible: Some(true),
        ..SetPresence::default()
    };
    let mine = set(&presence, ada, ada_mac.id(), hide);
    assert!(mine.invisible && mine.state() == PresenceState::Dnd);
    assert_eq!(heard(&mut bo_hears), [(ada, PresenceState::Offline, false)]);
    assert_eq!(
        heard(&mut ada_phone_hears),
        [(ada, PresenceState::Dnd, true)]
    );
    let now = presence.watch(bo_mac.id(), bo, &[ada]);
    assert_eq!(now.presences[0].state(), PresenceState::Offline);
    assert!(!now.presences[0].invisible, "not told to others");

    // Offline isn't a choice.
    let offline = SetPresence {
        state: PresenceState::Offline.into(),
        ..SetPresence::default()
    };
    assert_eq!(
        presence.set(ada, ada_mac.id(), &offline).unwrap_err(),
        contract::NOT_A_CHOICE
    );

    // Bo stops watching: Ada's changes no longer reach him.
    let _ = presence.watch(bo_mac.id(), bo, &[]);
    let back = SetPresence {
        invisible: Some(false),
        ..SetPresence::default()
    };
    set(&presence, ada, ada_mac.id(), back);
    assert!(heard(&mut bo_hears).is_empty());
}

#[test]
fn the_tick_lets_go_of_what_is_gone() {
    let sessions = Sessions::default();
    let presence = Presence::new(sessions.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (bo_mac, _bo_hears, _) = open(&sessions, bo);
    let (ada_mac, _ada_hears, _) = open(&sessions, ada);
    presence.connections_changed(ada);
    presence.connections_changed(bo);
    let _ = presence.watch(bo_mac.id(), bo, &[ada]);
    assert_eq!(presence.held(), 2);
    drop(bo_mac);
    presence.tick();
    assert!(
        presence.state().watching.is_empty(),
        "Bo's connection is gone"
    );
    assert!(presence.state().watchers.is_empty());
    // Ada leaves: kept through the grace period.
    drop(ada_mac);
    presence.connections_changed(ada);
    presence.tick();
    assert!(presence.state().people.contains_key(&ada));
}

/// G65: a Welcome says whether the person's presence is held. Someone
/// never seen isn't; once connected they are, and still after leaving
/// with nothing chosen (online is a choice a waking device takes as told).
#[test]
fn a_person_s_presence_is_held_after_they_leave() {
    let sessions = Sessions::default();
    let presence = Presence::new(sessions.clone());
    let ada = Uuid::now_v7();
    assert!(!presence.holds(ada), "never seen");
    let (ada_mac, _ada_hears, _) = open(&sessions, ada);
    presence.connections_changed(ada);
    assert!(presence.holds(ada));
    drop(ada_mac);
    presence.connections_changed(ada);
    presence.tick();
    // Offline for an hour, then for longer than a choice is kept.
    let gone_for = |presence: &Presence, d: Duration| {
        let mut state = presence.state();
        let p = state.people.get_mut(&ada).expect("held");
        p.shown = Shown::OFFLINE;
        p.absent_since = Some(Instant::now() - d);
    };
    gone_for(&presence, Duration::from_secs(60 * 60));
    presence.tick();
    assert!(presence.holds(ada), "kept with nothing chosen");
    gone_for(&presence, CHOICE_KEPT + Duration::from_secs(1));
    presence.tick();
    assert!(!presence.holds(ada), "a day with nothing open: let go");
}
