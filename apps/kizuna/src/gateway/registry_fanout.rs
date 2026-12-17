//! Who is connected, and what goes to whom: pushes to a person's
//! connections, a channel's new messages to its subscribers, and the
//! heads each heartbeat carries. Split from [`super`] to keep it small.

use std::collections::HashSet;

use uuid::Uuid;

use super::{Push, Sessions};

/// A new message's pushes (O7): `all` for everyone, but `own` for its
/// author's sessions (their copy carries the send's idempotency key, which
/// nobody else's may).
#[derive(Debug, Clone, Copy)]
pub struct Copies<'a> {
    pub all: &'a Push,
    /// The author, and their copy.
    pub own: Option<(Uuid, &'a Push)>,
}

impl<'a> Copies<'a> {
    /// `push` for everyone alike.
    #[must_use]
    pub fn same(push: &'a Push) -> Self {
        Self {
            all: push,
            own: None,
        }
    }

    /// What `principal`'s sessions get.
    pub(super) fn of(self, principal: Uuid) -> &'a Push {
        match self.own {
            Some((author, own)) if author == principal => own,
            _ => self.all,
        }
    }
}

impl Sessions {
    /// The kizuna sessions of `principal` with a connection open here.
    #[must_use]
    pub fn connected(&self, principal: Uuid) -> HashSet<Uuid> {
        self.table()
            .sessions
            .values()
            .filter(|e| e.detached.is_none())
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

    /// The heads of `connection`'s channels that this node knows (those
    /// published here since it started), for its heartbeat.
    #[must_use]
    pub fn heads_of(&self, connection: Uuid) -> Vec<(Uuid, u64)> {
        let table = self.table();
        table
            .sessions
            .get(&connection)
            .map(|e| {
                e.channels
                    .iter()
                    .filter_map(|c| table.heads.get(c).map(|seq| (*c, *seq)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The people signed in here (connected or waiting to be resumed),
    /// each once.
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
    /// sessions here: to those of `listeners` (the people who may see
    /// it) `message` if they subscribed to the channel (its author their
    /// own copy, O7), then `head` either way. A session subscribed whose
    /// person isn't a listener (since lost `see`: banned, a role removed,
    /// the channel made private) gets nothing. The channel's head (from
    /// `head.at`) is noted for heartbeats.
    pub fn publish(&self, channel: Uuid, listeners: &[Uuid], message: Copies<'_>, head: &Push) {
        let mut table = self.table();
        if let Some(at) = head.at {
            let known = table.heads.entry(at.channel).or_default();
            *known = (*known).max(at.seq);
        }
        if listeners.is_empty() {
            return;
        }
        let who: HashSet<Uuid> = listeners.iter().copied().collect();
        for entry in table.sessions.values_mut() {
            if let Some(c) = entry.caller
                && who.contains(&c.principal)
            {
                if entry.channels.contains(&channel) {
                    entry.push(message.of(c.principal));
                }
                entry.push(head);
            }
        }
    }
}
