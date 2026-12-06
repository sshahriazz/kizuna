//! The node's open sessions: how many (admission), how many per IP address,
//! and a handle to close each one (operators: `kizuna ops sessions`,
//! `kizuna ops close-session`).
//!
//! It is also the identity module's [`SessionListener`] (slice 3.3): when a
//! sign-in session ends, each of its connections is told
//! `Control.SignedOut` and closed at once, and the person's other
//! connections get `identity.session_revoked`; a new sign-in sends them
//! `identity.session_opened`. One node for now; across nodes this goes
//! through NATS later.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use kizuna_contract_envelope::SignedOutReason;
use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_module_identity::{Ended, SessionEnd, SessionListener};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use super::metrics;

/// Events waiting for one connection; past this a push closes it as too
/// slow (it reconnects and fetches afresh). Room for a burst in a busy
/// channel (slice 6.1: a message and its head each); the queue only takes
/// memory as it fills.
pub const EVENT_QUEUE: usize = 64;

/// An event for one connection: its `Event.type` and payload (encoded once,
/// shared by every connection it goes to).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Push {
    pub kind: &'static str,
    pub payload: Arc<[u8]>,
}

/// Who is signed in on a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    pub principal: Uuid,
    /// Their kizuna session (the token's), not the connection.
    pub session: Uuid,
}

/// What a session task listens to.
/// How a session is ended from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Closed properly (close code 1012): the app reconnects.
    Close,
    /// Dropped with no close frame, as a crashed session task would leave
    /// it (chaos tooling, slice 2.6; never in prod).
    Drop,
}

pub struct Signals {
    /// An operator closed it, or (chaos tooling) killed it.
    pub closed: oneshot::Receiver<Ending>,
    /// Its sign-in ended (revoked, signed out, account turned off).
    pub signed_out: oneshot::Receiver<SignedOutReason>,
    pub events: mpsc::Receiver<Push>,
}

/// The reason a client is told for a session that ended for `why`.
#[must_use]
pub fn reason_of(why: SessionEnd) -> SignedOutReason {
    match why {
        SessionEnd::Expired => SignedOutReason::Expired,
        SessionEnd::Revoked => SignedOutReason::Revoked,
        SessionEnd::Unknown => SignedOutReason::Unknown,
        SessionEnd::AccountDisabled => SignedOutReason::AccountDisabled,
    }
}

/// What operators see of one session (never its token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub ip: String,
    pub client_version: String,
    pub platform: String,
    /// The person signed in on it; none for a signed-out app (ping only).
    #[serde(default)]
    pub principal: Option<String>,
    /// Unix time in milliseconds when it opened.
    pub opened_unix_ms: u64,
    pub age_ms: u64,
}

struct Entry {
    ip: IpAddr,
    client_version: String,
    platform: String,
    caller: Option<Caller>,
    opened_unix_ms: u64,
    opened: Instant,
    close: Option<oneshot::Sender<Ending>>,
    signed_out: Option<oneshot::Sender<SignedOutReason>>,
    events: mpsc::Sender<Push>,
    /// The channels it hears messages of (slice 6.1; at most
    /// `SUBSCRIBE_MAX`), gone with it.
    channels: Vec<Uuid>,
}

impl Entry {
    /// Queues `push`; a connection too far behind is closed instead.
    fn push(&mut self, push: &Push) {
        if self.events.try_send(push.clone()).is_err()
            && let Some(close) = self.close.take()
        {
            let _ = close.send(Ending::Close);
            metrics::rate_limited("event_queue");
        }
    }
}

#[derive(Default)]
struct Table {
    sessions: HashMap<Uuid, Entry>,
    per_ip: HashMap<IpAddr, usize>,
}

/// Every open session on this node. Cheap to clone.
#[derive(Clone, Default)]
pub struct Sessions(Arc<Mutex<Table>>);

/// A session's place in [`Sessions`]: dropping it (the session ending, a
/// panic included) removes it.
pub struct Registered {
    sessions: Sessions,
    id: Uuid,
}

impl Registered {
    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        let mut table = self.sessions.table();
        if let Some(entry) = table.sessions.remove(&self.id) {
            if let Some(n) = table.per_ip.get_mut(&entry.ip) {
                *n -= 1;
                if *n == 0 {
                    table.per_ip.remove(&entry.ip);
                }
            }
            metrics::session_ended();
        }
    }
}

impl Sessions {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Open sessions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.table().sessions.len()
    }

    /// Open sessions from `ip`.
    #[must_use]
    pub fn count_from(&self, ip: IpAddr) -> usize {
        self.table().per_ip.get(&ip).copied().unwrap_or(0)
    }

    /// Adds a session, signed in as `caller` (or not).
    pub fn register(
        &self,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
        caller: Option<Caller>,
    ) -> (Registered, Signals) {
        let id = Uuid::now_v7();
        let (close, closed) = oneshot::channel();
        let (signed_out_tx, signed_out) = oneshot::channel();
        let (events_tx, events) = mpsc::channel(EVENT_QUEUE);
        let opened_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let mut table = self.table();
        table.sessions.insert(
            id,
            Entry {
                ip,
                client_version: client_version.to_owned(),
                platform: platform.to_owned(),
                caller,
                opened_unix_ms,
                opened: Instant::now(),
                close: Some(close),
                signed_out: Some(signed_out_tx),
                events: events_tx,
                channels: Vec::new(),
            },
        );
        *table.per_ip.entry(ip).or_default() += 1;
        drop(table);
        metrics::session_started();
        (
            Registered {
                sessions: self.clone(),
                id,
            },
            Signals {
                closed,
                signed_out,
                events,
            },
        )
    }

    /// The kizuna sessions of `principal` with a connection open here.
    #[must_use]
    pub fn connected(&self, principal: Uuid) -> HashSet<Uuid> {
        self.table()
            .sessions
            .values()
            .filter_map(|e| e.caller)
            .filter(|c| c.principal == principal)
            .map(|c| c.session)
            .collect()
    }

    /// Sends `push` to `principal`'s connections here, except those of
    /// kizuna session `except` (the one that caused it already knows).
    pub fn push_to(&self, principal: Uuid, except: Uuid, push: &Push) {
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.principal == principal && c.session != except)
            {
                entry.push(push);
            }
        }
    }

    /// Sends `push` to the connections here of every one of `principals`
    /// (a workspace's members, say), except those of kizuna session
    /// `except` (the one that caused it already has the reply). One node
    /// for now; across nodes this goes through NATS later.
    pub fn push_to_each(&self, principals: &[Uuid], except: Uuid, push: &Push) {
        if principals.is_empty() {
            return;
        }
        let who: HashSet<Uuid> = principals.iter().copied().collect();
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.session != except && who.contains(&c.principal))
            {
                entry.push(push);
            }
        }
    }

    /// Connection `connection` hears messages of exactly `channels` from
    /// now on (checked by the caller).
    pub fn subscribe(&self, connection: Uuid, channels: &[Uuid]) {
        if let Some(entry) = self.table().sessions.get_mut(&connection) {
            entry.channels = channels.to_vec();
        }
    }

    /// The channels connection `connection` hears.
    #[cfg(test)]
    #[must_use]
    pub fn subscribed(&self, connection: Uuid) -> Vec<Uuid> {
        self.table()
            .sessions
            .get(&connection)
            .map(|e| e.channels.clone())
            .unwrap_or_default()
    }

    /// The people signed in here, each once.
    #[must_use]
    pub fn principals(&self) -> Vec<Uuid> {
        let set: HashSet<Uuid> = self
            .table()
            .sessions
            .values()
            .filter_map(|e| e.caller.map(|c| c.principal))
            .collect();
        set.into_iter().collect()
    }

    /// A new message in `channel` (slice 6.1), in one pass over the
    /// connections here: to those of `listeners` (the people who may see
    /// it) `message` if they subscribed to the channel, then `head`
    /// either way. A connection subscribed whose person isn't a listener
    /// (since lost `see`: banned, a role removed, the channel made
    /// private) gets nothing.
    pub fn publish(&self, channel: Uuid, listeners: &[Uuid], message: &Push, head: &Push) {
        if listeners.is_empty() {
            return;
        }
        let who: HashSet<Uuid> = listeners.iter().copied().collect();
        for entry in self.table().sessions.values_mut() {
            if entry.caller.is_some_and(|c| who.contains(&c.principal)) {
                if entry.channels.contains(&channel) {
                    entry.push(message);
                }
                entry.push(head);
            }
        }
    }

    /// Every open session, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        let table = self.table();
        let mut out: Vec<SessionInfo> = table
            .sessions
            .iter()
            .map(|(id, e)| SessionInfo {
                id: id.to_string(),
                ip: e.ip.to_string(),
                client_version: e.client_version.clone(),
                platform: e.platform.clone(),
                principal: e.caller.map(|c| c.principal.to_string()),
                opened_unix_ms: e.opened_unix_ms,
                age_ms: u64::try_from(e.opened.elapsed().as_millis()).unwrap_or(u64::MAX),
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id)); // UUIDv7: by opening time
        out
    }

    /// Asks session `id` to close (the client reconnects); false if there
    /// is no such session or it is already closing.
    pub fn close(&self, id: Uuid) -> bool {
        self.end(id, Ending::Close)
    }

    /// Drops session `id` without closing it (chaos tooling): the app sees
    /// the connection vanish, as if the session task had crashed.
    pub fn kill(&self, id: Uuid) -> bool {
        self.end(id, Ending::Drop)
    }

    fn end(&self, id: Uuid, how: Ending) -> bool {
        let close = self
            .table()
            .sessions
            .get_mut(&id)
            .and_then(|e| e.close.take());
        close.is_some_and(|c| c.send(how).is_ok())
    }
}

impl SessionListener for Sessions {
    fn opened(&self, principal: Uuid, session: &sessions::Session) {
        let push = Push {
            kind: sessions::SESSION_OPENED,
            payload: sessions::SessionOpened {
                session: Some(session.clone()),
            }
            .encode_to_vec()
            .into(),
        };
        let new = Uuid::from_slice(&session.id).ok();
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.principal == principal && Some(c.session) != new)
            {
                entry.push(&push);
            }
        }
    }

    fn ended(&self, ended: &[Ended], why: SessionEnd) {
        let reason = reason_of(why);
        let mut table = self.table();
        for gone in ended {
            let push = Push {
                kind: sessions::SESSION_REVOKED,
                payload: sessions::SessionRevoked {
                    session_id: gone.session_id.as_bytes().to_vec(),
                }
                .encode_to_vec()
                .into(),
            };
            for entry in table.sessions.values_mut() {
                let Some(caller) = entry.caller else { continue };
                if caller.session == gone.session_id {
                    if let Some(tell) = entry.signed_out.take() {
                        let _ = tell.send(reason);
                    }
                } else if caller.principal == gone.principal_id {
                    entry.push(&push);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_counted_per_ip_and_removed_when_dropped() {
        let sessions = Sessions::default();
        let a: IpAddr = "203.0.113.1".parse().unwrap();
        let b: IpAddr = "203.0.113.2".parse().unwrap();
        let (one, _rx1) = sessions.register(a, "0.1.0", "macos", None);
        let (two, _rx2) = sessions.register(a, "0.1.0", "linux", None);
        let (three, _rx3) = sessions.register(b, "0.1.0", "windows", None);
        assert_eq!(
            (
                sessions.len(),
                sessions.count_from(a),
                sessions.count_from(b)
            ),
            (3, 2, 1)
        );
        let list = sessions.list();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, one.id().to_string(), "oldest first");
        drop(two);
        drop(three);
        assert_eq!(
            (
                sessions.len(),
                sessions.count_from(a),
                sessions.count_from(b)
            ),
            (1, 1, 0)
        );
        drop(one);
        assert_eq!(sessions.len(), 0);
    }

    #[test]
    fn closing_signals_the_session_once() {
        let sessions = Sessions::default();
        let (reg, mut signals) =
            sessions.register("127.0.0.1".parse().unwrap(), "0.1.0", "macos", None);
        assert!(signals.closed.try_recv().is_err());
        assert!(sessions.close(reg.id()));
        assert!(signals.closed.try_recv().is_ok());
        assert!(!sessions.close(reg.id()), "already closing");
        assert!(!sessions.close(Uuid::now_v7()), "no such session");
    }

    fn caller(principal: Uuid, session: Uuid) -> Option<Caller> {
        Some(Caller { principal, session })
    }

    #[test]
    fn an_ended_session_is_signed_out_and_the_persons_other_connections_hear_it() {
        let sessions = Sessions::default();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let (ana, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let (mac, pc, bo_mac) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        // The Mac twice (two windows), the PC, Bo, and a signed-out app.
        let (_m1, mut mac1) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
        let (_m2, mut mac2) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
        let (_p, mut pc_rx) = sessions.register(ip, "0.1.0", "windows", caller(ana, pc));
        let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, bo_mac));
        let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
        assert_eq!(sessions.connected(ana), HashSet::from([mac, pc]));

        sessions.ended(
            &[Ended {
                principal_id: ana,
                session_id: mac,
            }],
            SessionEnd::Revoked,
        );
        for rx in [&mut mac1, &mut mac2] {
            assert_eq!(rx.signed_out.try_recv(), Ok(SignedOutReason::Revoked));
        }
        let pushed = pc_rx.events.try_recv().unwrap();
        assert_eq!(pushed.kind, sessions::SESSION_REVOKED);
        assert_eq!(
            sessions::SessionRevoked::decode(&*pushed.payload)
                .unwrap()
                .session_id,
            mac.as_bytes().to_vec()
        );
        assert!(pc_rx.signed_out.try_recv().is_err(), "the PC stays");
        assert!(bo_rx.events.try_recv().is_err(), "Bo hears nothing");
        assert!(nobody.events.try_recv().is_err());

        // Turned off at the identity server: told so.
        sessions.ended(
            &[Ended {
                principal_id: bo,
                session_id: bo_mac,
            }],
            SessionEnd::AccountDisabled,
        );
        assert_eq!(
            bo_rx.signed_out.try_recv(),
            Ok(SignedOutReason::AccountDisabled)
        );
    }

    #[test]
    fn a_new_sign_in_is_announced_to_the_persons_other_connections_only() {
        let sessions = Sessions::default();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let ana = Uuid::now_v7();
        let (mac, phone) = (Uuid::now_v7(), Uuid::now_v7());
        let (_m, mut mac_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
        let (_p, mut phone_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, phone));
        let new = sessions::Session {
            id: phone.as_bytes().to_vec(),
            device_name: "Phone".into(),
            ..Default::default()
        };
        sessions.opened(ana, &new);
        let pushed = mac_rx.events.try_recv().unwrap();
        assert_eq!(pushed.kind, sessions::SESSION_OPENED);
        assert_eq!(
            sessions::SessionOpened::decode(&*pushed.payload)
                .unwrap()
                .session
                .unwrap()
                .device_name,
            "Phone"
        );
        assert!(phone_rx.events.try_recv().is_err(), "not to itself");
    }

    #[test]
    fn a_push_to_members_reaches_each_of_their_connections_but_the_senders() {
        let sessions = Sessions::default();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let (ana, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (ana_mac, ana_pc) = (Uuid::now_v7(), Uuid::now_v7());
        let (_a1, mut mac) = sessions.register(ip, "0.1.0", "macos", caller(ana, ana_mac));
        let (_a2, mut pc) = sessions.register(ip, "0.1.0", "windows", caller(ana, ana_pc));
        let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, Uuid::now_v7()));
        let (_c, mut cy_rx) = sessions.register(ip, "0.1.0", "linux", caller(cy, Uuid::now_v7()));
        let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
        let push = Push {
            kind: "conversation.channel_created",
            payload: Arc::from(&b"x"[..]),
        };
        sessions.push_to_each(&[ana, bo], ana_mac, &push);
        assert!(mac.events.try_recv().is_err(), "the sender has the reply");
        assert_eq!(pc.events.try_recv().unwrap(), push, "Ana's other device");
        assert_eq!(bo_rx.events.try_recv().unwrap(), push);
        assert!(cy_rx.events.try_recv().is_err(), "not a member");
        assert!(nobody.events.try_recv().is_err());
        sessions.push_to_each(&[], ana_mac, &push);
        assert!(pc.events.try_recv().is_err());
    }

    /// A message goes to the subscribed connections of the people who may
    /// see it, the head to all their connections; a subscriber who isn't
    /// one of them (lost `see` since subscribing) gets neither.
    #[test]
    fn a_message_reaches_subscribed_listeners_only() {
        let sessions = Sessions::default();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let (ana, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (ana_mac, bo_mac, cy_mac) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (a, mut ana_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, ana_mac));
        let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, bo_mac));
        let (c, mut cy_rx) = sessions.register(ip, "0.1.0", "macos", caller(cy, cy_mac));
        let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
        let (channel, other) = (Uuid::now_v7(), Uuid::now_v7());
        sessions.subscribe(a.id(), &[other, channel]);
        sessions.subscribe(c.id(), &[channel]);
        assert_eq!(sessions.subscribed(a.id()), [other, channel]);
        let mut principals = sessions.principals();
        principals.sort_unstable();
        let mut expected = vec![ana, bo, cy];
        expected.sort_unstable();
        assert_eq!(principals, expected, "signed in, each once");
        let message = Push {
            kind: "messaging.message_posted",
            payload: Arc::from(&b"m"[..]),
        };
        let head = Push {
            kind: "messaging.channel_head_advanced",
            payload: Arc::from(&b"h"[..]),
        };
        // Cy is subscribed but no longer a listener.
        sessions.publish(channel, &[ana, bo], &message, &head);
        assert_eq!(ana_rx.events.try_recv().unwrap(), message);
        assert_eq!(ana_rx.events.try_recv().unwrap(), head);
        assert_eq!(bo_rx.events.try_recv().unwrap(), head, "not subscribed");
        assert!(bo_rx.events.try_recv().is_err());
        assert!(cy_rx.events.try_recv().is_err(), "lost see: nothing");
        assert!(nobody.events.try_recv().is_err());
        // Subscriptions go with the connection.
        let cy_conn = c.id();
        drop(c);
        assert!(sessions.subscribed(cy_conn).is_empty());
        assert_eq!(sessions.principals().len(), 2);
        sessions.subscribe(a.id(), &[]);
        sessions.publish(channel, &[ana], &message, &head);
        assert_eq!(ana_rx.events.try_recv().unwrap(), head, "unsubscribed");
        assert!(ana_rx.events.try_recv().is_err());
    }

    #[test]
    fn a_connection_that_falls_behind_is_closed() {
        let sessions = Sessions::default();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let ana = Uuid::now_v7();
        let (_m, mut slow) = sessions.register(ip, "0.1.0", "macos", caller(ana, Uuid::now_v7()));
        let new = sessions::Session::default();
        for _ in 0..=EVENT_QUEUE {
            sessions.opened(ana, &new);
        }
        assert!(slow.closed.try_recv().is_ok());
    }
}
