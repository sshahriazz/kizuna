//! Presence (slice 8.1; docs/02 §9.8, docs/03 §1: never stored): who is
//! online, idle, do not disturb or offline, held in memory and worked out
//! from the person's open connections and their choice.
//!
//! - **Worked out** ([`work_out`]): no connection open for [`GRACE`] →
//!   offline (a reconnect within it doesn't flicker); else their choice (do
//!   not disturb until a time, or idle); else idle when every open device
//!   is away (auto-idle), online otherwise. Invisible shows as offline to
//!   everyone else; the person sees themselves as they chose.
//! - **Told** when it changes, only to the connections watching the
//!   person: as others see it, or, to the person's own connections that
//!   watch themselves (their avatar's dot, the presence picker), as they
//!   see it. Nothing is told unasked, and nothing while a lock is held.
//! - **Watching** ([`Presence::watch`]): each connection names whom it
//!   watches (the visible rows of a member list, DM partners, open profile
//!   cards, itself), checked by the caller; the set is replaced each time.
//! - **The tick** ([`Presence::tick`], every [`TICK`]): ends grace periods
//!   and do-not-disturb that ran out, and lets go of what belonged to
//!   connections that are gone and of people offline for [`CHOICE_KEPT`].
//! - **The do not disturb schedule** (13.3, [`schedule`]): inside it the
//!   person shows as do not disturb, unless they chose it themselves (their
//!   own end shows); after it, as they chose. Flipped at the window's edges
//!   by a timer on this node.
//!
//! One map behind a lock on one node (a person's change touches one entry
//! and the watchers of one person); shards by person (docs/02 §6.2) and
//! `rt.presence.*` come with clustering (15.5).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kizuna_contract_identity::presence::{self as contract, Message as _, PresenceState};
use uuid::Uuid;

use super::registry::{Push, Sessions};

#[path = "presence_schedule.rs"]
pub mod schedule;

/// How long after a person's last connection goes they are still shown as
/// they were (a reconnect within it changes nothing).
pub const GRACE: Duration = Duration::from_secs(10);
/// How often [`Presence::tick`] runs: someone whose last connection went
/// shows as offline within `GRACE + TICK`.
pub const TICK: Duration = Duration::from_secs(2);
/// How long a person's presence (their choice, online included) is kept
/// with nothing open; a Welcome says whether it still is
/// ([`Presence::holds`]), and apps send theirs again when it isn't.
pub const CHOICE_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// What the person chose; the default is online.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Choice {
    #[default]
    Online,
    Idle,
    /// Until then (Unix ms); 0: until changed.
    Dnd(i64),
}

/// How a person is shown: to themselves (`invisible` as chosen) or, after
/// [`Shown::public`], to others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    state: PresenceState,
    dnd_until_ms: i64,
    invisible: bool,
}

impl Shown {
    const OFFLINE: Self = Self {
        state: PresenceState::Offline,
        dnd_until_ms: 0,
        invisible: false,
    };

    /// As everyone else sees it.
    fn public(self) -> Self {
        if self.invisible { Self::OFFLINE } else { self }
    }

    fn to_contract(self, who: Uuid) -> contract::Presence {
        contract::Presence {
            principal_id: who.as_bytes().to_vec(),
            state: self.state.into(),
            dnd_until_ms: self.dnd_until_ms,
            invisible: self.invisible,
        }
    }
}

struct Person {
    choice: Choice,
    invisible: bool,
    /// As last told, the person's own view.
    shown: Shown,
    /// When their last connection went (kept once offline: how long ago).
    absent_since: Option<Instant>,
    /// Inside their do not disturb schedule (13.3), until then (Unix ms;
    /// 0: a schedule that never ends).
    scheduled: Option<i64>,
}

impl Default for Person {
    fn default() -> Self {
        Self {
            choice: Choice::Online,
            invisible: false,
            shown: Shown::OFFLINE,
            absent_since: None,
            scheduled: None,
        }
    }
}

/// How `person` is shown now, with `live` their open connections, `away`
/// the connections that said they are away. A do-not-disturb that ran out
/// goes back to online. Inside their schedule: do not disturb, unless they
/// chose it themselves (theirs shows).
fn work_out(
    person: &mut Person,
    live: &[Uuid],
    away: &HashSet<Uuid>,
    now: Instant,
    now_ms: i64,
) -> Shown {
    if live.is_empty() {
        if person.shown.state == PresenceState::Offline {
            return person.shown;
        }
        let since = *person.absent_since.get_or_insert(now);
        return if now.saturating_duration_since(since) >= GRACE {
            Shown {
                invisible: person.invisible,
                ..Shown::OFFLINE
            }
        } else {
            person.shown
        };
    }
    person.absent_since = None;
    if let Choice::Dnd(until) = person.choice
        && until != 0
        && until <= now_ms
    {
        person.choice = Choice::Online;
    }
    let (state, dnd_until_ms) = match (person.choice, person.scheduled) {
        (Choice::Dnd(until), _) | (_, Some(until)) => (PresenceState::Dnd, until),
        (Choice::Idle, None) => (PresenceState::Idle, 0),
        (Choice::Online, None) if live.iter().all(|c| away.contains(c)) => (PresenceState::Idle, 0),
        (Choice::Online, None) => (PresenceState::Online, 0),
    };
    Shown {
        state,
        dnd_until_ms,
        invisible: person.invisible,
    }
}

/// A change to tell, with the connections to tell it to: the person's own
/// view to their own watching connections, and (if what others see
/// changed) that view to the others watching.
struct Told {
    who: Uuid,
    mine: (Shown, Vec<Uuid>),
    theirs: Option<(Shown, Vec<Uuid>)>,
}

fn listed(set: Option<&HashSet<Uuid>>) -> Vec<Uuid> {
    set.map(|s| s.iter().copied().collect()).unwrap_or_default()
}

#[derive(Default)]
struct State {
    people: HashMap<Uuid, Person>,
    /// Watched person → the connections of others watching them.
    watchers: HashMap<Uuid, HashSet<Uuid>>,
    /// Person → their own connections watching themselves.
    own: HashMap<Uuid, HashSet<Uuid>>,
    /// Connection → whom it watches (others), and whose it is if it
    /// watches itself.
    watching: HashMap<Uuid, (Vec<Uuid>, Option<Uuid>)>,
    /// Connections whose device is away.
    away: HashSet<Uuid>,
}

impl State {
    fn refresh(&mut self, who: Uuid, live: &[Uuid], now: Instant, now_ms: i64) -> Option<Told> {
        let person = self.people.entry(who).or_default();
        let before = person.shown;
        let after = work_out(person, live, &self.away, now, now_ms);
        if after == before {
            return None;
        }
        person.shown = after;
        let theirs = (after.public() != before.public())
            .then(|| (after.public(), listed(self.watchers.get(&who))));
        Some(Told {
            who,
            mine: (after, listed(self.own.get(&who))),
            theirs,
        })
    }

    /// `connection` watches nobody any more.
    fn unwatch(&mut self, connection: Uuid) {
        let Some((others, me)) = self.watching.remove(&connection) else {
            return;
        };
        let leave = |map: &mut HashMap<Uuid, HashSet<Uuid>>, who: Uuid| {
            if let Some(set) = map.get_mut(&who) {
                set.remove(&connection);
                if set.is_empty() {
                    map.remove(&who);
                }
            }
        };
        for who in others {
            leave(&mut self.watchers, who);
        }
        if let Some(me) = me {
            leave(&mut self.own, me);
        }
    }
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Everyone's presence on this node. Cheap to clone.
#[derive(Clone)]
pub struct Presence {
    state: Arc<Mutex<State>>,
    sessions: Sessions,
    /// The schedule's timer: whom to ask about ([`schedule`]).
    wake: Arc<schedule::Wake>,
}

impl Presence {
    #[must_use]
    pub fn new(sessions: Sessions) -> Self {
        Self {
            state: Arc::default(),
            sessions,
            wake: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells what changed; connection `except` already has it in its
    /// reply.
    fn tell(&self, told: Vec<Told>, except: Uuid) {
        for t in told {
            let (mine, mut to) = t.mine;
            to.retain(|c| *c != except);
            let push = Push::new(
                contract::PRESENCE_CHANGED,
                mine.to_contract(t.who).encode_to_vec(),
            );
            self.sessions.push_to_connections(&to, &push);
            if let Some((theirs, to)) = t.theirs {
                let push = Push::new(
                    contract::PRESENCE_CHANGED,
                    theirs.to_contract(t.who).encode_to_vec(),
                );
                self.sessions.push_to_connections(&to, &push);
            }
        }
    }

    /// `who` opened or closed a connection: worked out again now (a close
    /// starts the grace period; the tick ends it). Someone who comes
    /// online has their schedule asked about ([`schedule`]).
    pub fn connections_changed(&self, who: Uuid) {
        let live = self.sessions.live_connections(who);
        let mut state = self.state();
        let arrived = !live.is_empty()
            && state
                .people
                .get(&who)
                .is_none_or(|p| p.shown.state == PresenceState::Offline);
        let told = state.refresh(who, &live, Instant::now(), now_ms());
        drop(state);
        if arrived {
            self.wake.ask(who);
        }
        self.tell(told.into_iter().collect(), Uuid::nil());
    }

    /// `who`'s choice, invisible and their connection `connection`'s
    /// away, as asked; their own presence after it.
    ///
    /// # Errors
    /// [`contract::NOT_A_CHOICE`] for `state` offline (nothing changes).
    pub fn set(
        &self,
        who: Uuid,
        connection: Uuid,
        asked: &contract::SetPresence,
    ) -> Result<contract::Presence, &'static str> {
        let choice = match asked.state() {
            PresenceState::Unspecified => None,
            PresenceState::Online => Some(Choice::Online),
            PresenceState::Idle => Some(Choice::Idle),
            PresenceState::Dnd => Some(Choice::Dnd(asked.dnd_until_ms.max(0))),
            PresenceState::Offline => return Err(contract::NOT_A_CHOICE),
        };
        let live = self.sessions.live_connections(who);
        let mut state = self.state();
        match asked.away {
            Some(true) => {
                state.away.insert(connection);
            }
            Some(false) => {
                state.away.remove(&connection);
            }
            None => {}
        }
        let person = state.people.entry(who).or_default();
        if let Some(choice) = choice {
            person.choice = choice;
        }
        if let Some(invisible) = asked.invisible {
            person.invisible = invisible;
        }
        let told = state.refresh(who, &live, Instant::now(), now_ms());
        let mine = state
            .people
            .get(&who)
            .map_or(Shown::OFFLINE, |p| p.shown)
            .to_contract(who);
        drop(state);
        self.tell(told.into_iter().collect(), connection);
        Ok(mine)
    }

    /// Whether `who` chose do not disturb, and it hasn't run out: no
    /// alerts then (13.2).
    #[must_use]
    pub fn in_dnd(&self, who: Uuid) -> bool {
        self.state()
            .people
            .get(&who)
            .is_some_and(|p| match p.choice {
                Choice::Dnd(until) => until == 0 || until > now_ms(),
                _ => false,
            })
    }

    /// How `me` sees each of `people` now, as the member list orders them
    /// (4.3): 0 online, 1 idle, 2 do not disturb, 3 offline (invisible to
    /// others). One lock for them all.
    #[must_use]
    pub fn ranks(&self, me: Uuid, people: &[Uuid]) -> Vec<i16> {
        let state = self.state();
        people
            .iter()
            .map(|p| {
                let shown = state.people.get(p).map_or(Shown::OFFLINE, |x| {
                    if *p == me { x.shown } else { x.shown.public() }
                });
                match shown.state {
                    PresenceState::Online => 0,
                    PresenceState::Idle => 1,
                    PresenceState::Dnd => 2,
                    PresenceState::Offline | PresenceState::Unspecified => 3,
                }
            })
            .collect()
    }

    /// The connections watching `who` (not their own): those told when
    /// their profile changes too (3.4).
    #[must_use]
    pub fn watchers_of(&self, who: Uuid) -> Vec<Uuid> {
        listed(self.state().watchers.get(&who))
    }

    /// Whom `connection` watches, itself aside.
    #[must_use]
    pub fn watched(&self, connection: Uuid) -> Vec<Uuid> {
        self.state()
            .watching
            .get(&connection)
            .map(|(others, _)| others.clone())
            .unwrap_or_default()
    }

    /// `connection` stops watching each of `people` (they no longer share
    /// a workspace, 10.4 follow-up); the rest it watches stay.
    pub fn stop_watching(&self, connection: Uuid, people: &[Uuid]) {
        let mut state = self.state();
        if let Some((others, _)) = state.watching.get_mut(&connection) {
            others.retain(|p| !people.contains(p));
        }
        for who in people {
            if let Some(set) = state.watchers.get_mut(who) {
                set.remove(&connection);
                if set.is_empty() {
                    state.watchers.remove(who);
                }
            }
        }
    }

    /// `connection` (`me`'s) watches exactly `people` from now on (those
    /// the caller checked `me` may see); their presence now.
    #[must_use]
    pub fn watch(&self, connection: Uuid, me: Uuid, people: &[Uuid]) -> contract::Presences {
        let mut state = self.state();
        state.unwatch(connection);
        let others: Vec<Uuid> = people.iter().copied().filter(|p| *p != me).collect();
        let itself = people.contains(&me).then_some(me);
        for who in &others {
            state.watchers.entry(*who).or_default().insert(connection);
        }
        if itself.is_some() {
            state.own.entry(me).or_default().insert(connection);
        }
        if !others.is_empty() || itself.is_some() {
            state.watching.insert(connection, (others, itself));
        }
        let presences = people
            .iter()
            .map(|p| {
                let shown = state.people.get(p).map_or(Shown::OFFLINE, |x| {
                    if *p == me { x.shown } else { x.shown.public() }
                });
                shown.to_contract(*p)
            })
            .collect();
        contract::Presences { presences }
    }

    /// Whether `who`'s presence is held here: one of their connections was
    /// open within [`CHOICE_KEPT`], so what they last chose (online
    /// included) stands. Asked before their new connection registers.
    #[must_use]
    pub fn holds(&self, who: Uuid) -> bool {
        self.state().people.contains_key(&who)
    }

    /// Ends grace periods and do-not-disturb that ran out, and lets go of
    /// what belonged to connections gone and of people offline for longer
    /// than [`CHOICE_KEPT`] (a choice of online too: another device of
    /// theirs, waking, takes it as told).
    pub fn tick(&self) {
        let (live, known) = self.sessions.live();
        let (now, ms) = (Instant::now(), now_ms());
        let mut state = self.state();
        state.away.retain(|c| known.contains(c));
        let gone: Vec<Uuid> = state
            .watching
            .keys()
            .filter(|c| !known.contains(c))
            .copied()
            .collect();
        for c in gone {
            state.unwatch(c);
        }
        let everyone: HashSet<Uuid> = state.people.keys().chain(live.keys()).copied().collect();
        let mut told = Vec::new();
        for who in everyone {
            let theirs = live.get(&who).map_or(&[][..], Vec::as_slice);
            told.extend(state.refresh(who, theirs, now, ms));
        }
        state.people.retain(|who, p| {
            let offline = p.shown.state == PresenceState::Offline && !live.contains_key(who);
            let long_gone = p
                .absent_since
                .is_none_or(|s| now.saturating_duration_since(s) > CHOICE_KEPT);
            !(offline && long_gone)
        });
        drop(state);
        self.tell(told, Uuid::nil());
    }

    /// People held now (tests).
    #[cfg(test)]
    fn held(&self) -> usize {
        self.state().people.len()
    }
}

#[cfg(test)]
#[path = "presence_tests.rs"]
mod tests;
