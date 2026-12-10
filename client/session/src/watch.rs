//! One small entity per topic (plan step C2.2, ADR 038): the redraws.
//!
//! GPUI re-renders a notified view and every view above it, and a cached
//! view (`.cached(style)`) is reused unless it was notified itself, so a
//! view must wake only for what it shows. Each [`Topic`] a view shows has
//! one [`Watch`] entity, made when first asked for and dropped when no view
//! holds it; when a poll reports the topic changed, the session notifies
//! that entity and nothing else. A view observes the watches of the topics
//! it reads ([`observe_topic`]; a [`crate::Feed`] does it for a view model)
//! and notifies itself only when what it shows changed.
//!
//! The session itself is notified only for what the binding keeps (the
//! announcement, the identity host), never for a topic.

use std::collections::HashMap;

use gpui::{AppContext as _, Context, Entity, Subscription, WeakEntity};
use kizuna_client_engine::{Revision, Topic};

use crate::Session;

/// One topic's entity: notified when its topic changes, with the
/// revision it changed to.
///
/// [`Topic::SlowDown`]'s is also notified as the countdown's shown second
/// changes (no new revision): a view model showing the seconds takes the
/// time in its arguments, and its feed is made with
/// [`crate::Feed::new_timed`], so each tick brings the time up to date.
#[derive(Debug)]
pub struct Watch {
    topic: Topic,
    revision: Revision,
}

impl Watch {
    /// The topic watched.
    #[must_use]
    pub fn topic(&self) -> Topic {
        self.topic
    }

    /// The topic's revision when this was last notified (or made).
    #[must_use]
    pub fn revision(&self) -> Revision {
        self.revision
    }
}

/// A topic a view observes: its watch, held, and the observation. Dropping
/// it ends both.
pub struct Observed {
    topic: Topic,
    _watch: Entity<Watch>,
    _observing: Subscription,
}

impl Observed {
    /// The topic observed.
    #[must_use]
    pub fn topic(&self) -> Topic {
        self.topic
    }
}

/// Calls `on_change` on the view `cx` belongs to whenever `topic` changes,
/// for as long as the returned [`Observed`] is kept (it holds the watch, so
/// the observation can't go quiet). Not from inside an update of the
/// session: it asks the session for the watch (a double lease panics).
pub fn observe_topic<V: 'static>(
    session: &Entity<Session>,
    topic: Topic,
    cx: &mut Context<V>,
    on_change: impl FnMut(&mut V, Entity<Watch>, &mut Context<V>) + 'static,
) -> Observed {
    let watch = session.update(cx, |s, cx| s.watch(topic, cx));
    let observing = cx.observe(&watch, on_change);
    Observed {
        topic,
        _watch: watch,
        _observing: observing,
    }
}

/// The watches made so far, by topic. Weak: a watch lives as long as a view
/// holds it, and a topic nobody shows (a channel closed long ago) costs
/// nothing.
#[derive(Default)]
pub(crate) struct Watches {
    by_topic: HashMap<Topic, WeakEntity<Watch>>,
    /// How many there were after the last sweep: the next sweep waits
    /// until there are twice as many, so making watches stays O(1) each.
    swept: usize,
}

/// The fewest watches kept before a sweep is worth it.
const SWEEP_FROM: usize = 32;

impl Watches {
    /// `topic`'s watch, if a view still holds it.
    pub(crate) fn get(&self, topic: Topic) -> Option<Entity<Watch>> {
        self.by_topic.get(&topic).and_then(WeakEntity::upgrade)
    }

    /// Topics with an entry (some may be held no more).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.by_topic.len()
    }

    fn insert(&mut self, topic: Topic, watch: &Entity<Watch>) {
        if self.by_topic.len() >= (2 * self.swept).max(SWEEP_FROM) {
            self.by_topic.retain(|_, w| w.upgrade().is_some());
            self.swept = self.by_topic.len();
        }
        self.by_topic.insert(topic, watch.downgrade());
    }

    fn forget(&mut self, topic: Topic) {
        self.by_topic.remove(&topic);
    }
}

impl Session {
    /// `topic`'s entity: observe it to hear when the topic changes. The
    /// same entity for every view asking while one holds it.
    ///
    /// **Hold it while you observe it.** The session keeps only a weak
    /// handle, so a watch nobody holds is dropped, and an observation of it
    /// never fires again. [`observe_topic`] holds it for you.
    pub fn watch(&mut self, topic: Topic, cx: &mut Context<Self>) -> Entity<Watch> {
        if let Some(watch) = self.watches.get(topic) {
            return watch;
        }
        let revision = self.engine.revision(topic);
        let watch = cx.new(|_| Watch { topic, revision });
        self.watches.insert(topic, &watch);
        watch
    }

    /// Notifies `topic`'s watch, if a view holds one.
    pub(crate) fn notify_topic(&mut self, topic: Topic, cx: &mut Context<Self>) {
        let Some(watch) = self.watches.get(topic) else {
            self.watches.forget(topic);
            return;
        };
        let revision = self.engine.revision(topic);
        watch.update(cx, |w, cx| {
            w.revision = revision;
            cx.notify();
        });
    }
}
