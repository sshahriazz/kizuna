//! [`ChannelView`]: a channel's model kept by its view and rebuilt in
//! place, so a refresh makes only the rows that changed and says how the
//! list changed ([`ListEdit`]).
//!
//! ```text
//! // When the channel shows:
//! let mut view = ChannelView::new(&engine, args);
//! // After each poll: first the notices, then the refresh.
//! for notice in &update.notices {
//!     if let Notice::Sent { local, id, .. } = notice { view.sent(*local, *id); }
//! }
//! let update = view.refresh(&engine, &args);
//! for edit in &update.edits { /* reset, splice, push, remove, remeasure */ }
//! if update.refresh.redraw() { cx.notify(); }
//! // When K7 says a row it faded out is gone (`VirtualListEvent::Removed`;
//! // only the fade waits on it, the next build takes the row out anyway):
//! if view.removed(position) { view.refresh(&engine, &args); }
//! ```

use std::collections::{HashMap, HashSet};

use kizuna_client_core::backend::{ChatMessage, MessageId, MessageKind};
use kizuna_client_engine::Engine;
use kizuna_client_store::{LocalId, Outgoing};

use super::context::Context;
use super::edits::{Keyed, ListEdit, diff};
use super::spine::{Gone, Slot, Walk, walk};
use super::{ChannelArgs, ChannelModel, ChannelRow, RowKey, build, frame, sig, topics, words};
use crate::{Refresh, Rows, Stamp, Window};

/// What [`ChannelView::refresh`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListUpdate {
    /// Whether the view must redraw ([`Refresh`]'s meaning).
    pub refresh: Refresh,
    /// How the loaded rows changed, for the list, in order.
    pub edits: Vec<ListEdit>,
    /// How many rows were made (the rest were kept as they were).
    pub built: usize,
}

impl ListUpdate {
    fn current() -> Self {
        Self {
            refresh: Refresh::Current,
            edits: Vec::new(),
            built: 0,
        }
    }
}

/// A channel's model, kept while its view shows it (one per open channel).
#[derive(Debug, Clone)]
pub struct ChannelView {
    args: ChannelArgs,
    stamp: Stamp,
    model: ChannelModel,
    /// Each loaded row's key and signature, in order: what the list has.
    spine: Vec<Keyed>,
    /// The rows in the window, by key, with the signature each was made at.
    built: HashMap<RowKey, (u64, ChannelRow)>,
    /// Yours that reached the server while the view lived: their rows keep
    /// the key they had on their way.
    aliases: HashMap<MessageId, LocalId>,
    /// Deleted while the list had them.
    gone: HashMap<MessageId, Gone>,
    /// Deleted before they showed: tombstones.
    tombstones: HashSet<MessageId>,
    /// The window reached the newest at the last build.
    at_latest: bool,
    /// The list took a row out: rebuild whatever the revisions say.
    stale: bool,
    builds: u64,
}

impl ChannelView {
    /// The model for `args`, built now.
    #[must_use]
    pub fn new(engine: &Engine, args: ChannelArgs) -> Self {
        let mut view = Self {
            stamp: Stamp::default(),
            model: ChannelModel::empty(args.channel),
            args: args.clone(),
            spine: Vec::new(),
            built: HashMap::new(),
            aliases: HashMap::new(),
            gone: HashMap::new(),
            tombstones: HashSet::new(),
            at_latest: false,
            stale: true,
            builds: 0,
        };
        view.rebuild(engine, &args);
        view
    }

    /// The model as last built.
    #[must_use]
    pub fn model(&self) -> &ChannelModel {
        &self.model
    }

    /// The model, the view done with.
    #[must_use]
    pub fn into_model(self) -> ChannelModel {
        self.model
    }

    /// The arguments it was built for.
    #[must_use]
    pub fn args(&self) -> &ChannelArgs {
        &self.args
    }

    /// How many times it was built, the first included.
    #[must_use]
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// Built for `args`, and nothing it reads has changed since.
    #[must_use]
    pub fn is_current(&self, engine: &Engine, args: &ChannelArgs) -> bool {
        !self.stale && self.args == *args && self.stamp.is_current(engine)
    }

    /// Rebuilds the model for `args` if it isn't current: how the list
    /// changed, and whether to redraw. Call it after every poll that
    /// changed topics (after [`ChannelView::sent`] for its notices), and
    /// whenever the arguments change (scrolling moves the window; the
    /// minute turns).
    pub fn refresh(&mut self, engine: &Engine, args: &ChannelArgs) -> ListUpdate {
        if self.is_current(engine, args) {
            return ListUpdate::current();
        }
        self.rebuild(engine, args)
    }

    /// Your message `local` reached the server as `id` (the engine's
    /// `Notice::Sent`): its row keeps its key, so the list sees it change,
    /// not leave and come back. Only that: missed, the row changes key
    /// (yours on its way leaves, the server's message arrives in its
    /// place), and it still shows once.
    pub fn sent(&mut self, local: LocalId, id: MessageId) {
        self.aliases.insert(id, local);
    }

    /// The list took out the row at `position` it was fading out (K7's
    /// `VirtualListEvent::Removed`, after a [`ListEdit::Remove`]): true if
    /// it was one, and the next refresh rebuilds without it. Only the fade
    /// waits on this: never told, the next build takes the row out anyway
    /// (a splice), so the rows never depend on it.
    pub fn removed(&mut self, position: usize) -> bool {
        let Some((key, _)) = self.spine.get(position).copied() else {
            return false;
        };
        let id = match key {
            RowKey::Message(id) => Some(id),
            RowKey::Local(local) => self
                .aliases
                .iter()
                .find(|(_, l)| **l == local)
                .map(|(id, _)| *id),
            RowKey::Top | RowKey::Day(_) | RowKey::NewMessages => None,
        };
        let Some(id) = id.filter(|id| self.gone.get(id) == Some(&Gone::Leaving)) else {
            return false;
        };
        self.gone.insert(id, Gone::Vanished);
        self.spine.retain(|(k, _)| *k != key);
        self.built.remove(&key);
        self.stale = true;
        true
    }

    /// The key of message `id`'s row.
    fn key_of(&self, id: MessageId) -> RowKey {
        self.aliases
            .get(&id)
            .map_or(RowKey::Message(id), |local| RowKey::Local(*local))
    }

    /// Messages deleted since the last build: those the list had leave,
    /// the others are tombstones. A row in `window` fades out (their keys,
    /// for [`ListEdit::Remove`]) for this build only; one out of it leaves
    /// at once, as does every row that faded on the last build, told
    /// ([`ChannelView::removed`]) or not: the key diff takes them out.
    /// Forgets the ones no longer loaded.
    fn deletes(&mut self, loaded: &[ChatMessage], window: Window) -> Vec<RowKey> {
        for gone in self.gone.values_mut() {
            *gone = Gone::Vanished;
        }
        let mut leaving = Vec::new();
        let mut tombstones = HashSet::new();
        let mut had: Option<HashMap<RowKey, usize>> = None;
        for m in loaded {
            if !matches!(m.kind, MessageKind::Deleted) || self.gone.contains_key(&m.id) {
                continue;
            }
            let key = self.key_of(m.id);
            let had = had.get_or_insert_with(|| {
                self.spine
                    .iter()
                    .enumerate()
                    .map(|(at, (k, _))| (*k, at))
                    .collect()
            });
            match had.get(&key) {
                Some(at) if !self.tombstones.contains(&m.id) => {
                    if (window.start()..window.end()).contains(at) {
                        self.gone.insert(m.id, Gone::Leaving);
                        leaving.push(key);
                    } else {
                        self.gone.insert(m.id, Gone::Vanished);
                    }
                }
                _ => {
                    tombstones.insert(m.id);
                }
            }
        }
        if !self.gone.is_empty() {
            let ids: HashSet<MessageId> = loaded.iter().map(|m| m.id).collect();
            self.gone.retain(|id, _| ids.contains(id));
        }
        self.tombstones = tombstones;
        leaving
    }

    fn rebuild(&mut self, engine: &Engine, args: &ChannelArgs) -> ListUpdate {
        let switched = args.channel != self.args.channel;
        if switched {
            self.spine.clear();
            self.built.clear();
            self.aliases.clear();
            self.gone.clear();
            self.tombstones.clear();
            self.at_latest = false;
        }
        let cx = Context::read(engine, args);
        let messages = engine.messages();
        let window = messages.window(args.channel);
        let outgoing: Vec<&Outgoing> = messages.outgoing(args.channel).collect();
        let leaving = window.map_or_else(Vec::new, |w| self.deletes(w.messages(), args.window));
        let spine = window
            .map(|w| {
                walk(&Walk {
                    window: w,
                    outgoing: &outgoing,
                    marker: engine.read_states().new_messages_marker(args.channel),
                    calendar: cx.calendar,
                    aliases: &self.aliases,
                    gone: &self.gone,
                })
            })
            .unwrap_or_default();

        // A leaving row keeps the signature it had: it isn't made again.
        let had: HashMap<RowKey, u64> = if self.gone.is_empty() {
            HashMap::new()
        } else {
            self.spine.iter().copied().collect()
        };
        let keyed: Vec<Keyed> = spine
            .slots
            .iter()
            .map(|slot| {
                let key = slot.key();
                let kept = match slot {
                    Slot::Leaving { .. } => had.get(&key).copied(),
                    _ => None,
                };
                (key, kept.unwrap_or_else(|| sig::of(slot, &cx)))
            })
            .collect();
        let at_latest = window.is_some_and(|w| w.at_latest());
        let mut edits = if switched {
            // Another channel: the list starts again, whatever it holds.
            vec![ListEdit::Reset]
        } else {
            diff(&self.spine, &keyed, self.at_latest && at_latest)
        };
        if edits.first() != Some(&ListEdit::Reset) {
            edits.extend(
                leaving
                    .iter()
                    .filter_map(|key| keyed.iter().position(|(k, _)| k == key))
                    .map(ListEdit::Remove),
            );
        }

        // The window's rows: kept where their signature is, made where not.
        let mut made = 0;
        let mut built = HashMap::with_capacity(args.window.len());
        let rows = Rows::collect(
            args.window,
            keyed.len(),
            spine.slots.iter().zip(&keyed),
            |_, (slot, (key, sig))| {
                let row = match self.built.remove(key) {
                    Some((had, row)) if had == *sig => row,
                    _ => {
                        made += 1;
                        build::row(slot, &cx)
                    }
                };
                built.insert(*key, (*sig, row.clone()));
                row
            },
        );

        let (state, note, present) = frame(window, keyed.is_empty(), spine.unread_above);
        let model = ChannelModel {
            channel: args.channel,
            state,
            note,
            present,
            a11y_label: words::region(cx.channel_name),
            empty: super::empty::empty_words(engine, args, cx.channel_name),
            keys: keyed.iter().map(|(key, _)| *key).collect(),
            rows,
        };
        self.stamp = Stamp::read(engine, topics(args));
        self.built = built;
        self.spine = keyed;
        self.at_latest = at_latest;
        self.stale = false;
        self.builds = self.builds.saturating_add(1);
        if self.args != *args {
            self.args = args.clone();
        }
        let refresh = if model == self.model {
            Refresh::Same
        } else {
            self.model = model;
            Refresh::Changed
        };
        ListUpdate {
            refresh,
            edits,
            built: made,
        }
    }
}
