//! Held messages (slice 10.4): each workspace's messages waiting for a
//! moderator, oldest first, a page at a time
//! (`messaging.fetch_held_messages`), with how many wait in all; fetched
//! once asked for and again on every signed-in connection not resumed.
//!
//! - A decision (yours answered, or `messaging.held_message_updated`
//!   from another moderator) takes the message off the queue at once; a
//!   new one held makes the queue stale: its first page is fetched again
//!   ([`HeldMessages::take_stale`]).
//! - Signing out or in forgets them.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, CommandId, HeldMessage, HeldQuery, HeldStatus, MessagingReply, Push, Reply,
    WorkspaceId,
};

/// One workspace's queue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Queue {
    /// Oldest first.
    held: Vec<HeldMessage>,
    /// How many wait in all (the server's count).
    total: u32,
    more: bool,
    loaded: bool,
    /// The fetch on its way, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    error: Option<String>,
    stale: bool,
}

/// The held messages store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeldMessages {
    queues: BTreeMap<WorkspaceId, Queue>,
}

impl HeldMessages {
    /// `workspace`'s messages waiting for a moderator, oldest first.
    #[must_use]
    pub fn get(&self, workspace: WorkspaceId) -> &[HeldMessage] {
        self.queues.get(&workspace).map_or(&[], |q| &q.held)
    }

    /// How many wait in `workspace` (the server's count).
    #[must_use]
    pub fn total(&self, workspace: WorkspaceId) -> u32 {
        self.queues.get(&workspace).map_or(0, |q| q.total)
    }

    #[must_use]
    pub fn loaded(&self, workspace: WorkspaceId) -> bool {
        self.queues.get(&workspace).is_some_and(|q| q.loaded)
    }

    #[must_use]
    pub fn fetching(&self, workspace: WorkspaceId) -> bool {
        self.queues
            .get(&workspace)
            .is_some_and(|q| q.fetching.is_some())
    }

    #[must_use]
    pub fn error(&self, workspace: WorkspaceId) -> Option<&str> {
        self.queues.get(&workspace)?.error.as_deref()
    }

    /// The workspaces whose queue was asked for.
    pub fn workspaces(&self) -> impl Iterator<Item = WorkspaceId> + '_ {
        self.queues.keys().copied()
    }

    /// `workspace`'s first page.
    #[must_use]
    pub fn first_page(workspace: WorkspaceId) -> HeldQuery {
        HeldQuery {
            workspace,
            after: None,
            limit: 0,
        }
    }

    /// `workspace`'s next page, when there is more.
    #[must_use]
    pub fn next_page(&self, workspace: WorkspaceId) -> Option<HeldQuery> {
        let q = self.queues.get(&workspace).filter(|q| q.more)?;
        Some(HeldQuery {
            after: Some(q.held.last()?.id),
            ..Self::first_page(workspace)
        })
    }

    /// Fetch `id` went for `query`; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId, query: &HeldQuery) -> bool {
        let q = self.queues.entry(query.workspace).or_default();
        q.stale = false;
        q.fetching.replace((id, query.after.is_some())).is_none()
    }

    /// The queues a new held message came to (once each): the caller
    /// fetches their first page again.
    pub fn take_stale(&mut self) -> Vec<WorkspaceId> {
        self.queues
            .iter_mut()
            .filter_map(|(w, q)| std::mem::take(&mut q.stale).then_some(*w))
            .collect()
    }

    /// Forgets them (signed out, or someone else signed in); the
    /// workspaces that had a queue.
    pub fn clear(&mut self) -> Vec<WorkspaceId> {
        std::mem::take(&mut self.queues).into_keys().collect()
    }

    /// The server's answer to command `id`; the workspace whose queue it
    /// changed, if any.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<WorkspaceId> {
        let fetched = self
            .queues
            .iter_mut()
            .find(|(_, q)| q.fetching.is_some_and(|(f, _)| f == id));
        if let Some((workspace, q)) = fetched {
            let next = q.fetching.take().is_some_and(|(_, next)| next);
            match result {
                Ok(Reply::Messaging(MessagingReply::HeldPage(page))) => {
                    if !next {
                        q.held.clear();
                    }
                    for h in &page.held {
                        q.held.retain(|have| have.id != h.id);
                        q.held.push(h.clone());
                    }
                    q.total = page.total;
                    q.more = page.more;
                    q.loaded = true;
                    q.error = None;
                }
                Ok(_) => q.error = Some(BackendError::NotUnderstood.message().to_owned()),
                Err(e) => q.error = Some(e.message().to_owned()),
            }
            return Some(*workspace);
        }
        match result {
            Ok(Reply::Messaging(MessagingReply::Held(decided))) => self.updated(decided),
            _ => None,
        }
    }

    /// Something the server pushed; the workspace whose queue it changed,
    /// if any.
    pub fn pushed(&mut self, push: &Push) -> Option<WorkspaceId> {
        match push {
            Push::HeldMessageUpdated(now) => self.updated(now),
            _ => None,
        }
    }

    /// One held message now: decided, off the queue; newly held, the
    /// queue is stale.
    fn updated(&mut self, now: &HeldMessage) -> Option<WorkspaceId> {
        let q = self.queues.get_mut(&now.workspace)?;
        let listed = q.held.iter().position(|h| h.id == now.id);
        match (now.status, listed) {
            (HeldStatus::Pending, None) => {
                q.stale = true;
                None
            }
            (HeldStatus::Pending, Some(_)) => None,
            (HeldStatus::Approved | HeldStatus::Rejected, Some(at)) => {
                q.held.remove(at);
                q.total = q.total.saturating_sub(1);
                Some(now.workspace)
            }
            (HeldStatus::Approved | HeldStatus::Rejected, None) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::HeldPage;

    use super::*;
    use crate::test_id as id;

    fn held(name: &str, status: HeldStatus) -> HeldMessage {
        HeldMessage {
            id: id(name),
            workspace: id("team"),
            channel: id("general"),
            author: id("mei"),
            text: Some(name.into()),
            reply_to: None,
            matched: "word".into(),
            status,
            held_at_ms: 1,
            decided_by: None,
            decided_at_ms: None,
            reason: String::new(),
            message: None,
        }
    }

    #[test]
    fn the_queue_pages_and_loses_what_is_decided() {
        let mut h = HeldMessages::default();
        let team = id("team");
        assert!(h.asked(1, &HeldMessages::first_page(team)));
        let page = HeldPage {
            held: vec![
                held("a", HeldStatus::Pending),
                held("b", HeldStatus::Pending),
            ],
            more: true,
            total: 3,
        };
        let answer = Ok(Reply::Messaging(MessagingReply::HeldPage(page)));
        assert_eq!(h.replied(1, &answer), Some(team));
        assert_eq!(
            h.next_page(team).and_then(|q| q.after),
            Some(id::<HeldMessage>("b"))
        );
        let decided = Ok(Reply::Messaging(MessagingReply::Held(Box::new(held(
            "a",
            HeldStatus::Approved,
        )))));
        assert_eq!(h.replied(2, &decided), Some(team));
        assert_eq!((h.get(team).len(), h.total(team)), (1, 2));
        let new = Push::HeldMessageUpdated(Box::new(held("c", HeldStatus::Pending)));
        assert_eq!(h.pushed(&new), None);
        assert_eq!(h.take_stale(), [team]);
        assert_eq!(h.clear(), [team]);
    }
}
