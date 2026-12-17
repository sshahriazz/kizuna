//! Which connections are live, for presence (slice 8.1), pushes to chosen
//! connections, and a channel's changes to its subscribers (reactions,
//! 7.3). Split from [`super`] to keep it small.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{Copies, Push, Sessions};

impl Sessions {
    /// `principal`'s connections open here now (detached ones, waiting to
    /// be resumed, don't count).
    #[must_use]
    pub fn live_connections(&self, principal: Uuid) -> Vec<Uuid> {
        self.table()
            .sessions
            .iter()
            .filter(|(_, e)| {
                e.detached.is_none() && e.caller.is_some_and(|c| c.principal == principal)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Whose connection `connection` is, if it is here (detached too).
    #[must_use]
    pub fn principal_of(&self, connection: Uuid) -> Option<Uuid> {
        self.table()
            .sessions
            .get(&connection)
            .and_then(|e| e.caller.map(|c| c.principal))
    }

    /// Everyone with a connection open here, with those connections; and
    /// every session here (connected or detached), to let go of what
    /// belonged to the ones gone. One pass.
    #[must_use]
    pub fn live(&self) -> (HashMap<Uuid, Vec<Uuid>>, HashSet<Uuid>) {
        let table = self.table();
        let mut live: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (id, e) in &table.sessions {
            if let (None, Some(c)) = (e.detached, e.caller) {
                live.entry(c.principal).or_default().push(*id);
            }
        }
        (live, table.sessions.keys().copied().collect())
    }

    /// A change in `channel` that isn't a new message (a reaction, 7.3):
    /// `push` to the sessions of `listeners` (who may see it now)
    /// subscribed to the channel; nobody else. Its seq (`push.at`) is
    /// noted as the channel's head, so a subscriber that missed it sees
    /// the gap on its next heartbeat.
    pub fn publish_to_subscribed(&self, channel: Uuid, listeners: &[Uuid], push: &Push) {
        self.publish_copies_to_subscribed(channel, listeners, Copies::same(push));
    }

    /// [`Sessions::publish_to_subscribed`] for a new message (a thread
    /// reply, 9.3), its author's sessions getting their own copy (O7).
    pub fn publish_copies_to_subscribed(
        &self,
        channel: Uuid,
        listeners: &[Uuid],
        copies: Copies<'_>,
    ) {
        let mut table = self.table();
        if let Some(at) = copies.all.at {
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
                && entry.channels.contains(&channel)
            {
                entry.push(copies.of(c.principal));
            }
        }
    }

    /// Records `head` (the heartbeat's heads) and pushes it to every
    /// session of `listeners`: a thread reply's head goes to its followers
    /// only (9.3), its message to subscribers with
    /// [`Sessions::publish_to_subscribed`].
    pub fn publish_head(&self, listeners: &[Uuid], head: &Push) {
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
            if entry.caller.is_some_and(|c| who.contains(&c.principal)) {
                entry.push(head);
            }
        }
    }

    /// The people here with a connection subscribed to `channel` (typing,
    /// 8.2: who might hear it), each once.
    #[must_use]
    pub fn subscribers(&self, channel: Uuid) -> Vec<Uuid> {
        let who: HashSet<Uuid> = self
            .table()
            .sessions
            .values()
            .filter(|e| e.channels.contains(&channel))
            .filter_map(|e| e.caller.map(|c| c.principal))
            .collect();
        who.into_iter().collect()
    }

    /// Sends `push` to each of `connections` still here.
    pub fn push_to_connections(&self, connections: &[Uuid], push: &Push) {
        if connections.is_empty() {
            return;
        }
        let mut table = self.table();
        for id in connections {
            if let Some(entry) = table.sessions.get_mut(id) {
                entry.push(push);
            }
        }
    }

    /// Connection `connection` has `workspace`'s audit log open (or none:
    /// its own security activity), checked by the caller.
    pub fn watch_audit_log(&self, connection: Uuid, workspace: Option<Uuid>) {
        if let Some(entry) = self.table().sessions.get_mut(&connection) {
            entry.audit_log = workspace;
        }
    }

    /// The connections here with a workspace's audit log open: (the
    /// connection, its person, the workspace).
    #[must_use]
    pub fn audit_log_watchers(&self) -> Vec<(Uuid, Uuid, Uuid)> {
        self.table()
            .sessions
            .iter()
            .filter_map(|(id, e)| Some((*id, e.caller?.principal, e.audit_log?)))
            .collect()
    }
}
