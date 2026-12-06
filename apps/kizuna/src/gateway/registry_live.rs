//! Which connections are live, for presence (slice 8.1), and pushes to
//! chosen connections. Split from [`super`] to keep it small.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{Push, Sessions};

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
}
