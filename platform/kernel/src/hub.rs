//! In-process fan-out by topic (`channel:{id}`, `user:{id}`,
//! `ws:{id}:activity`; docs/02 §5.1).
//!
//! Each subscriber has its own bounded queue. Publishing never waits: a
//! subscriber whose queue is full misses the message (counted as dropped)
//! and must catch up on its own (a session resyncs by `channel_seq`), so
//! one slow subscriber never slows the rest.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc;

use crate::metrics;
use crate::tree::{HubInfo, Tree};

struct Inner<T> {
    name: &'static str,
    topics: Mutex<HashMap<String, Vec<mpsc::Sender<T>>>>,
    delivered: AtomicU64,
    dropped: AtomicU64,
}

/// What one publish did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Published {
    pub delivered: usize,
    /// Subscribers whose queue was full.
    pub dropped: usize,
}

/// A broadcast hub. Cheap to clone; clones share the topics.
pub struct Hub<T> {
    inner: Arc<Inner<T>>,
}

impl<T> Clone for Hub<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: Clone + Send + 'static> Hub<T> {
    pub(crate) fn new(name: &'static str, tree: &Tree) -> Self {
        let hub = Self {
            inner: Arc::new(Inner {
                name,
                topics: Mutex::new(HashMap::new()),
                delivered: AtomicU64::new(0),
                dropped: AtomicU64::new(0),
            }),
        };
        let weak = Arc::downgrade(&hub.inner);
        tree.hub(move || {
            let inner = weak.upgrade()?;
            let topics = inner.topics.lock().unwrap_or_else(PoisonError::into_inner);
            Some(HubInfo {
                name: name.to_owned(),
                topics: topics.len(),
                subscribers: topics.values().map(Vec::len).sum(),
                delivered: inner.delivered.load(Ordering::Relaxed),
                dropped: inner.dropped.load(Ordering::Relaxed),
            })
        });
        hub
    }

    fn topics(&self) -> MutexGuard<'_, HashMap<String, Vec<mpsc::Sender<T>>>> {
        self.inner
            .topics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Subscribes to `topic` with a queue of `capacity`; dropping the
    /// receiver unsubscribes.
    #[must_use]
    pub fn subscribe(&self, topic: &str, capacity: usize) -> mpsc::Receiver<T> {
        let (tx, rx) = mpsc::channel(capacity);
        self.topics().entry(topic.to_owned()).or_default().push(tx);
        rx
    }

    /// Sends `message` to every subscriber of `topic` without waiting.
    pub fn publish(&self, topic: &str, message: &T) -> Published {
        let mut out = Published::default();
        let mut topics = self.topics();
        let Some(subscribers) = topics.get_mut(topic) else {
            return out;
        };
        subscribers.retain(|tx| match tx.try_send(message.clone()) {
            Ok(()) => {
                out.delivered += 1;
                true
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                out.dropped += 1;
                true
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        });
        if subscribers.is_empty() {
            topics.remove(topic);
        }
        drop(topics);
        self.inner
            .delivered
            .fetch_add(out.delivered as u64, Ordering::Relaxed);
        if out.dropped > 0 {
            self.inner
                .dropped
                .fetch_add(out.dropped as u64, Ordering::Relaxed);
            metrics::hub_dropped(self.inner.name, out.dropped as u64);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_slow_subscriber_never_slows_the_rest() {
        let tree = Tree::new();
        let hub = Hub::<u32>::new("test.hub", &tree);
        let mut fast = hub.subscribe("channel:1", 8);
        let _slow = hub.subscribe("channel:1", 1);
        let mut other = hub.subscribe("channel:2", 8);
        assert_eq!(
            hub.publish("channel:1", &1),
            Published {
                delivered: 2,
                dropped: 0
            }
        );
        // The slow one's queue is full now; the fast one still gets it.
        assert_eq!(
            hub.publish("channel:1", &2),
            Published {
                delivered: 1,
                dropped: 1
            }
        );
        assert_eq!(fast.recv().await, Some(1));
        assert_eq!(fast.recv().await, Some(2));
        hub.publish("channel:2", &9);
        assert_eq!(other.recv().await, Some(9));
        let info = &tree.snapshot().hubs[0];
        assert_eq!(
            (info.topics, info.subscribers, info.delivered, info.dropped),
            (2, 3, 4, 1)
        );
    }

    #[tokio::test]
    async fn a_dropped_receiver_unsubscribes() {
        let tree = Tree::new();
        let hub = Hub::<u32>::new("test.hub", &tree);
        drop(hub.subscribe("user:7", 4));
        assert_eq!(hub.publish("user:7", &1), Published::default());
        assert_eq!(tree.snapshot().hubs[0].topics, 0);
    }
}
