//! Drafts (slice 6.4): where each of the person's drafts is
//! (`messaging.fetch_drafts`, fetched once asked for and again on every
//! signed-in connection), and a conversation's draft as its numbered
//! updates (Loro updates or snapshots: the composer merges them), fetched
//! after the last one known (`messaging.fetch_draft`).
//!
//! - Your change answered keeps its update under the number the server
//!   gave it; a snapshot replaces those before it; clearing empties it.
//!   When the server says the draft has many updates, the composer sends
//!   a snapshot next ([`Drafts::wants_snapshot`]).
//! - Another device's change (`messaging.draft_updated`) applies the same
//!   way; one past a gap fetches what's missing ([`Drafts::take_behind`]).
//! - Signing out or in forgets them.

use std::collections::{BTreeMap, HashMap};

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, DraftChange, DraftHead, DraftPushed, DraftUpdate,
    MessagingReply, Push, Reply,
};

/// One conversation's draft as known here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Kept {
    /// In number order.
    updates: Vec<DraftUpdate>,
    /// The last number known (an update's, or the clearing's).
    last_seq: u64,
    /// The server asked for a snapshot.
    compact: bool,
    /// Updates are missing: fetch after `last_seq`.
    behind: bool,
}

/// What a command on its way asked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Heads,
    Draft(ChannelId),
    Change(DraftChange),
}

/// The drafts store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drafts {
    heads: BTreeMap<ChannelId, DraftHead>,
    loaded: bool,
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    drafts: BTreeMap<ChannelId, Kept>,
    asked: HashMap<CommandId, Asked>,
}

impl Drafts {
    /// Where each draft is, newest change first.
    #[must_use]
    pub fn heads(&self) -> Vec<&DraftHead> {
        let mut heads: Vec<&DraftHead> = self.heads.values().collect();
        heads.sort_by_key(|h| std::cmp::Reverse((h.updated_at_ms, h.channel)));
        heads
    }

    /// `channel`'s draft head, if it has one.
    #[must_use]
    pub fn head(&self, channel: ChannelId) -> Option<&DraftHead> {
        self.heads.get(&channel)
    }

    /// `channel`'s draft as its updates, in number order (empty: none
    /// known, or cleared).
    #[must_use]
    pub fn updates(&self, channel: ChannelId) -> &[DraftUpdate] {
        self.drafts.get(&channel).map_or(&[], |d| &d.updates)
    }

    /// The last number known of `channel`'s draft: fetch what came after.
    #[must_use]
    pub fn last_seq(&self, channel: ChannelId) -> u64 {
        self.drafts.get(&channel).map_or(0, |d| d.last_seq)
    }

    /// The server asked for a snapshot of `channel`'s draft (many
    /// updates): the composer's next change is one.
    #[must_use]
    pub fn wants_snapshot(&self, channel: ChannelId) -> bool {
        self.drafts.get(&channel).is_some_and(|d| d.compact)
    }

    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Fetch `id` of the heads went.
    pub fn asked_heads(&mut self, id: CommandId) {
        self.wanted = true;
        self.asked.insert(id, Asked::Heads);
    }

    /// Fetch `id` of `channel`'s draft (after [`Drafts::last_seq`]) went.
    pub fn asked_draft(&mut self, id: CommandId, channel: ChannelId) {
        self.drafts.entry(channel).or_default().behind = false;
        self.asked.insert(id, Asked::Draft(channel));
    }

    /// Change `id` went.
    pub fn asked_change(&mut self, id: CommandId, change: DraftChange) {
        self.asked.insert(id, Asked::Change(change));
    }

    /// The drafts missing updates (once each): the caller fetches each
    /// after its last number.
    pub fn take_behind(&mut self) -> Vec<ChannelId> {
        self.drafts
            .iter_mut()
            .filter_map(|(c, d)| std::mem::take(&mut d.behind).then_some(*c))
            .collect()
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some(asked) = self.asked.remove(&id) else {
            return false;
        };
        let before = self.clone();
        let Ok(Reply::Messaging(reply)) = result else {
            if asked == Asked::Heads
                && let Err(e) = result
            {
                self.error = Some(e.message().to_owned());
            }
            return *self != before;
        };
        match (asked, reply) {
            (Asked::Heads, MessagingReply::Drafts(heads)) => {
                self.heads = heads.iter().map(|h| (h.channel, *h)).collect();
                self.loaded = true;
                self.error = None;
            }
            (Asked::Draft(channel), MessagingReply::Draft(draft)) => {
                if let Some(head) = draft.head {
                    self.heads.insert(channel, head);
                }
                let kept = self.drafts.entry(channel).or_default();
                for u in &draft.updates {
                    kept.add(u.seq, &u.update, 0);
                }
                if let Some(head) = draft.head
                    && head.cleared_seq > 0
                {
                    kept.cleared(head.cleared_seq);
                }
            }
            (Asked::Change(change), MessagingReply::DraftSaved { seq, compact }) => {
                let kept = self.drafts.entry(change.channel).or_default();
                if change.clear {
                    kept.cleared(*seq);
                } else {
                    kept.add(*seq, &change.update, change.replaces_seq);
                }
                kept.compact = *compact;
                if let Some(head) = self.heads.get_mut(&change.channel) {
                    head.last_seq = head.last_seq.max(*seq);
                    head.empty = change.clear;
                }
            }
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed (another device's change); true if
    /// anything changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::DraftUpdated(p) = push else {
            return false;
        };
        let before = self.clone();
        self.heard_from_elsewhere(p);
        *self != before
    }

    fn heard_from_elsewhere(&mut self, p: &DraftPushed) {
        let kept = self.drafts.entry(p.channel).or_default();
        if p.cleared {
            kept.cleared(p.seq);
        } else {
            // A snapshot stands alone; an update needs the one before it:
            // past a gap, it comes with what's missing, fetched after the
            // last one here.
            if p.replaces_seq == 0 && p.seq > kept.last_seq + 1 {
                kept.behind = true;
            } else {
                kept.add(p.seq, &p.update, p.replaces_seq);
            }
        }
        if let Some(head) = self.heads.get_mut(&p.channel) {
            head.last_seq = head.last_seq.max(p.seq);
            head.empty = p.cleared;
            if p.cleared {
                head.cleared_seq = p.seq;
            }
        }
    }
}

impl Kept {
    /// Update `seq`, replacing those up to `replaces_seq` (a snapshot);
    /// each number once.
    fn add(&mut self, seq: u64, update: &[u8], replaces_seq: u64) {
        if replaces_seq > 0 {
            self.updates.retain(|u| u.seq > replaces_seq);
        }
        if !self.updates.iter().any(|u| u.seq == seq) {
            let at = self.updates.partition_point(|u| u.seq < seq);
            self.updates.insert(
                at,
                DraftUpdate {
                    seq,
                    update: update.to_vec(),
                },
            );
        }
        self.last_seq = self.last_seq.max(seq);
    }

    /// Cleared at `seq`: what came before it goes.
    fn cleared(&mut self, seq: u64) {
        self.updates.retain(|u| u.seq > seq);
        self.last_seq = self.last_seq.max(seq);
        self.compact = false;
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::Draft;

    use super::*;
    use crate::test_id as id;

    fn change(update: &[u8], replaces_seq: u64, clear: bool) -> DraftChange {
        DraftChange {
            channel: id("general"),
            update: update.to_vec(),
            replaces_seq,
            clear,
        }
    }

    fn saved(seq: u64, compact: bool) -> Result<Reply, BackendError> {
        Ok(Reply::Messaging(MessagingReply::DraftSaved {
            seq,
            compact,
        }))
    }

    fn seqs(d: &Drafts) -> Vec<u64> {
        d.updates(id("general")).iter().map(|u| u.seq).collect()
    }

    #[test]
    fn changes_keep_their_numbers_and_snapshots_replace() {
        let mut d = Drafts::default();
        let general = id("general");
        d.asked_change(1, change(&[1], 0, false));
        d.asked_change(2, change(&[2], 0, false));
        assert!(d.replied(1, &saved(1, false)));
        assert!(d.replied(2, &saved(2, true)));
        assert_eq!(seqs(&d), [1, 2]);
        assert!(d.wants_snapshot(general));
        d.asked_change(3, change(&[9], 2, false));
        d.replied(3, &saved(3, false));
        assert_eq!(seqs(&d), [3]);
        assert!(!d.wants_snapshot(general));
        // Another device: an update after a gap is fetched.
        let pushed = |seq, cleared| {
            Push::DraftUpdated(DraftPushed {
                channel: general,
                seq,
                update: vec![7],
                replaces_seq: 0,
                cleared,
            })
        };
        assert!(d.pushed(&pushed(5, false)));
        assert_eq!(d.take_behind(), [general]);
        assert_eq!(d.last_seq(general), 3, "fetched after the last one here");
        d.asked_draft(4, general);
        let update = |seq: u64| DraftUpdate {
            seq,
            update: vec![7],
        };
        let draft = Draft {
            head: None,
            updates: vec![update(4), update(5)],
        };
        d.replied(4, &Ok(Reply::Messaging(MessagingReply::Draft(draft))));
        assert_eq!(seqs(&d), [3, 4, 5]);
        assert!(d.pushed(&pushed(6, true)));
        assert!(d.updates(general).is_empty() && d.last_seq(general) == 6);
    }

    #[test]
    fn heads_are_fetched_newest_first() {
        let mut d = Drafts::default();
        d.asked_heads(1);
        let head = |name: &str, at| DraftHead {
            channel: id(name),
            workspace: None,
            last_seq: 1,
            cleared_seq: 0,
            empty: false,
            updated_at_ms: at,
        };
        let heads = vec![head("old", 1), head("new", 2)];
        assert!(d.replied(1, &Ok(Reply::Messaging(MessagingReply::Drafts(heads)))));
        let order: Vec<ChannelId> = d.heads().iter().map(|h| h.channel).collect();
        assert_eq!(order, [id("new"), id("old")]);
        assert!(d.loaded() && d.wanted());
    }
}
