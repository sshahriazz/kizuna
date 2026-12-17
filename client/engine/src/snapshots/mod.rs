//! Opening from what this device kept, then syncing (O5, plan step C5.5):
//! the stores' snapshots in the [`LocalStore`] the host hands over
//! ([`Engine::open_local`]), so the app opens on the last state at once,
//! before (or without) the server.
//!
//! - **What is kept** ([`Table::Snapshots`], `record`): the person's
//!   workspaces in rail order (the rail), each workspace's channels and
//!   categories (the sidebar), the channels opened, most recent first,
//!   and each one's newest page with the originals it quotes and the
//!   threads under it (the channel windows). Not the policy, read
//!   states, names or presence: they wait for the server.
//! - **Written** as they change, together, at most every
//!   [`SNAPSHOT_EVERY`] (one batch, whole or nothing), and all at once
//!   when the computer sleeps or the host asks ([`Engine::keep_snapshots_now`],
//!   as the app quits). A window is kept only while loaded and at the
//!   newest; one forgotten (no longer recent) goes.
//! - **Opened** with the store, for the signed-in person only: shown at
//!   once (each store takes it only if it knows nothing yet), then the
//!   first connection catches up as any new one does (`resume`): the
//!   lists fetched again (what the server no longer lists goes), the
//!   opened channels subscribed, and one resync from where each kept
//!   window ends. Only the rail's workspaces come back, and only channels
//!   their lists or the DM list hold; what came back isn't written again until it
//!   changes. [`Engine::opened_from_cache`] says the rail came back, so
//!   the host needn't wait for the network to show it.
//! - **Gone with access:** a channel refused, archived or in a workspace
//!   gone leaves the windows and the opened (`forget_channels`), and so
//!   the store.
//! - **Never fatal:** a snapshot that can't be read is dropped (said in
//!   the log); another person's are deleted unread; a store that fails is
//!   let go as the outbox's is (wiped if damaged). Signing out or in, or
//!   the server ending the session, wipes the store (`kept_outbox`).

mod body;
mod directory;
mod dms;
mod message;
mod record;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kizuna_client_core::backend::{ChannelId, Moment};

use crate::local_store::{Batch, LocalStore, Table};
use crate::{Effect, Engine, Revision, Topic};
use record::{Owner, Part};

/// How long changes gather before they are written: a busy channel's
/// window is written once in that time, not at every message.
pub const SNAPSHOT_EVERY: Duration = Duration::from_secs(5);

/// The snapshots' part of the engine.
#[derive(Debug, Default)]
pub(crate) struct Snapshots {
    /// Changed since last written.
    dirty: BTreeSet<Part>,
    /// When they are written.
    due: Option<Moment>,
    /// The rail came back from the store.
    restored: bool,
    /// The topics the restore marked changed, at the revision it left
    /// them: as kept already, not written again unless changed since.
    fresh: BTreeMap<Topic, Revision>,
}

impl Engine {
    /// What this device keeps for the signed-in person (the store the
    /// host opened for them on this server), at launch with the session
    /// restored or after [`crate::Intent::SignedIn`]: the snapshots it
    /// holds are shown now (O5), and the outbox is kept in it
    /// ([`Engine::keep_outbox`], O4). Poll after it. False if it isn't
    /// kept (see [`Engine::keep_outbox`]).
    pub fn open_local(
        &mut self,
        mut store: Box<dyn LocalStore>,
        wall_ms: i64,
        now: Moment,
    ) -> bool {
        if self.local_owner().is_none()
            && let Some(owner) = self.outbox_owner()
        {
            self.restore_snapshots(store.as_mut(), owner.as_bytes());
        }
        self.keep_outbox(store, wall_ms, now)
    }

    /// The rail came back from what this device kept ([`Engine::open_local`]),
    /// for the person signed in now: there is something to show before
    /// the server answers.
    #[must_use]
    pub fn opened_from_cache(&self) -> bool {
        self.snapshots.restored
    }

    /// Lets go of the store, wiped, and of what waited to be written (the
    /// host asks: nothing of the person's may outlive the run, their
    /// session couldn't be kept).
    pub fn wipe_local(&mut self) {
        self.forget_kept_outbox();
        self.forget_snapshots();
    }

    /// Writes every snapshot now (the app quits; the computer sleeps),
    /// whatever changed.
    pub fn keep_snapshots_now(&mut self) {
        let mut all: BTreeSet<Part> = [Part::Rail, Part::Opened, Part::Dms].into();
        all.extend(self.channels.workspaces().map(Part::Channels));
        all.extend(
            self.messages
                .opened_channels()
                .iter()
                .copied()
                .map(Part::Window),
        );
        all.extend(std::mem::take(&mut self.snapshots.dirty));
        self.write_snapshots(all);
    }

    /// After each poll: what `topics` changed is written once
    /// [`SNAPSHOT_EVERY`] has passed since the first change waiting.
    pub(crate) fn snapshot_changes(&mut self, topics: &[Topic], now: Moment) {
        let fresh = std::mem::take(&mut self.snapshots.fresh);
        if self.local_owner().is_none() {
            self.snapshots.dirty.clear();
            self.snapshots.due = None;
            return;
        }
        let changed = topics
            .iter()
            .filter(|t| fresh.get(*t) != Some(&self.topics.revision(**t)))
            .filter_map(|t| part(*t));
        self.snapshots.dirty.extend(changed);
        if self.snapshots.dirty.is_empty() {
            return;
        }
        let due = *self.snapshots.due.get_or_insert(now + SNAPSHOT_EVERY);
        if due <= now {
            let dirty = std::mem::take(&mut self.snapshots.dirty);
            self.write_snapshots(dirty);
        }
    }

    /// When the changes waiting are written.
    pub(crate) fn snapshots_due(&self) -> Option<Moment> {
        self.snapshots.due
    }

    /// Someone else, or nobody, is signed in: nothing of the last person's
    /// is waiting, nor came back.
    pub(crate) fn forget_snapshots(&mut self) {
        self.snapshots = Snapshots::default();
    }

    /// Writes `parts` as they are now, in one batch.
    fn write_snapshots(&mut self, parts: BTreeSet<Part>) {
        self.snapshots.due = None;
        let Some(owner) = self.local_owner() else {
            return;
        };
        let mut batch = Batch::new();
        for part in parts {
            let key = record::key(&owner, part);
            let value = match part {
                Part::Rail => {
                    let list = self.workspaces.list();
                    Some(record::bytes(
                        &list
                            .iter()
                            .map(directory::encode_workspace)
                            .collect::<Vec<_>>(),
                    ))
                }
                Part::Opened => {
                    let opened = self.messages.opened_channels();
                    Some(record::bytes(
                        &opened.iter().map(|c| record::id(*c)).collect::<Vec<_>>(),
                    ))
                }
                Part::Dms => {
                    let list = self.dms.list();
                    (!list.is_empty()).then(|| record::bytes(&dms::encode(list)))
                }
                Part::Channels(w) => self
                    .channels
                    .get(w)
                    .map(|list| record::bytes(&directory::encode_channels(list))),
                Part::Window(c) => match self.messages.snapshot(c) {
                    Some(page) => Some(record::bytes(&message::encode(&page))),
                    // Scrolled back: what was kept stays.
                    None if self.messages.window(c).is_some() => continue,
                    None => None,
                },
            };
            match value {
                Some(Ok(value)) => batch.put(Table::Snapshots, key, value),
                Some(Err(why)) => {
                    self.warn_snapshots(&format!("one isn't kept ({why})"));
                    batch.delete(Table::Snapshots, key)
                }
                None => batch.delete(Table::Snapshots, key),
            };
        }
        if !batch.is_empty() {
            self.apply_local(&batch);
        }
    }

    /// Shows what `store` kept for `owner`, deleting what isn't theirs or
    /// can't be read. Only a store in this build's layout is read (a new
    /// one holds nothing; a newer one the outbox refuses).
    fn restore_snapshots(&mut self, store: &mut dyn LocalStore, owner: &Owner) {
        let entries = match store.format() {
            Ok(crate::kept_outbox::FORMAT) => store.scan(Table::Snapshots, &[]),
            Ok(_) => return,
            Err(e) => Err(e),
        };
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) => {
                self.warn_snapshots(&format!("not read ({e})"));
                return;
            }
        };
        let mut batch = Batch::new();
        let kept = record::read(entries, owner, &mut batch);
        if kept.others > 0 {
            self.warn_snapshots(&format!(
                "{} kept for someone else: dropped, never shown",
                kept.others
            ));
        }
        for why in &kept.damaged {
            self.warn_snapshots(&format!("one can't be read ({why}): dropped"));
        }
        if let Some(list) = kept.rail
            && self.workspaces.restore(list)
        {
            self.snapshots.restored = true;
            self.restored(Topic::Workspaces);
        }
        // Only the rail's workspaces, and the channels their lists or the
        // DM list hold: the rest (a workspace left, a channel gone) goes
        // from the store.
        let mut known: BTreeSet<ChannelId> = BTreeSet::new();
        if let Some(list) = kept.dms {
            known.extend(list.iter().map(|d| d.channel));
            if self.dms.restore(list) {
                self.restored(Topic::Dms);
                self.follow_dms();
            }
        }
        for list in kept.channels {
            let workspace = list.workspace_id;
            if self.workspaces.get(workspace).is_none() {
                batch.delete(
                    Table::Snapshots,
                    record::key(owner, Part::Channels(workspace)),
                );
                continue;
            }
            known.extend(list.channels.iter().map(|c| c.id));
            if self.channels.restore(list) {
                self.restored(Topic::Channels(workspace));
            }
        }
        let opened: Vec<ChannelId> = kept
            .opened
            .iter()
            .copied()
            .filter(|c| known.contains(c))
            .collect();
        if opened.len() != kept.opened.len() {
            // Kept again without them.
            self.snapshots.dirty.insert(Part::Opened);
        }
        let mut pages = Vec::new();
        for (channel, page) in kept.pages {
            if opened.contains(&channel) {
                pages.push((channel, page));
            } else {
                batch.delete(Table::Snapshots, record::key(owner, Part::Window(channel)));
            }
        }
        if !batch.is_empty()
            && let Err(e) = store.apply(&batch)
        {
            self.warn_snapshots(&format!("dropping what can't be read: {e}"));
        }
        let had_opened = !self.messages.opened_channels().is_empty();
        let filled: Vec<ChannelId> = self.messages.restore(&opened, pages);
        if !had_opened && !self.messages.opened_channels().is_empty() {
            self.restored(Topic::Subscriptions);
        }
        for channel in filled {
            self.restored(Topic::Messages(channel));
        }
    }

    /// `topic` changed by the restore: shown, not written again.
    fn restored(&mut self, topic: Topic) {
        self.topics.mark(topic);
        let revision = self.topics.revision(topic);
        self.snapshots.fresh.insert(topic, revision);
    }

    /// A line in the log about the snapshots.
    fn warn_snapshots(&mut self, what: &str) {
        self.effects
            .push(Effect::Warn(format!("the snapshots kept: {what}")));
    }
}

/// What a changed topic means for the snapshots.
fn part(topic: Topic) -> Option<Part> {
    match topic {
        Topic::Workspaces => Some(Part::Rail),
        Topic::Subscriptions => Some(Part::Opened),
        Topic::Dms => Some(Part::Dms),
        Topic::Channels(w) => Some(Part::Channels(w)),
        Topic::Messages(c) => Some(Part::Window(c)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
