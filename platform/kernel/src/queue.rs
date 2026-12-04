//! Named bounded queues between tasks (docs/02 §8): every queue has a
//! capacity sized for its use, and a full queue rejects at once
//! ([`Overloaded`], which callers map to `UNAVAILABLE` with retry) instead
//! of growing memory. Depth and rejections show in the tree.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::mpsc;

use crate::metrics;
use crate::tree::{QueueInfo, Tree};

/// The queue was full (or its receiver gone); the value comes back.
#[derive(Debug, PartialEq, Eq)]
pub struct Overloaded<T>(pub T);

impl<T> std::fmt::Display for Overloaded<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("overloaded: the queue is full")
    }
}

/// The sending side of a named bounded queue.
pub struct QueueSender<T> {
    name: &'static str,
    tx: mpsc::Sender<T>,
    rejected: Arc<AtomicU64>,
}

impl<T> Clone for QueueSender<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            tx: self.tx.clone(),
            rejected: Arc::clone(&self.rejected),
        }
    }
}

impl<T> QueueSender<T> {
    /// Queues `value` now, or refuses it.
    ///
    /// # Errors
    /// [`Overloaded`] (with the value) if the queue is full or closed.
    pub fn try_send(&self, value: T) -> Result<(), Overloaded<T>> {
        self.tx.try_send(value).map_err(|e| {
            self.rejected.fetch_add(1, Ordering::Relaxed);
            metrics::queue_rejected(self.name);
            Overloaded(match e {
                mpsc::error::TrySendError::Full(v) | mpsc::error::TrySendError::Closed(v) => v,
            })
        })
    }

    /// Items waiting now.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.tx.max_capacity() - self.tx.capacity()
    }
}

pub(crate) fn bounded<T: Send + 'static>(
    tree: &Tree,
    name: &'static str,
    capacity: usize,
) -> (QueueSender<T>, mpsc::Receiver<T>) {
    let (tx, rx) = mpsc::channel(capacity);
    let rejected = Arc::new(AtomicU64::new(0));
    let weak = tx.downgrade();
    let counted = Arc::downgrade(&rejected);
    tree.queue(move || {
        let tx = weak.upgrade()?;
        Some(QueueInfo {
            name: name.to_owned(),
            depth: tx.max_capacity() - tx.capacity(),
            capacity: tx.max_capacity(),
            rejected: counted.upgrade().map_or(0, |r| r.load(Ordering::Relaxed)),
        })
    });
    (QueueSender { name, tx, rejected }, rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_full_queue_rejects_and_counts() {
        let tree = Tree::new();
        let (tx, mut rx) = bounded::<u32>(&tree, "test.queue", 2);
        tx.try_send(1).unwrap();
        tx.try_send(2).unwrap();
        assert_eq!(tx.try_send(3), Err(Overloaded(3)));
        let info = &tree.snapshot().queues[0];
        assert_eq!((info.depth, info.capacity, info.rejected), (2, 2, 1));
        assert_eq!(rx.recv().await, Some(1));
        assert_eq!(tx.depth(), 1);
        tx.try_send(3).unwrap();
    }

    #[tokio::test]
    async fn a_queue_leaves_the_tree_with_its_senders() {
        let tree = Tree::new();
        let (tx, rx) = bounded::<u32>(&tree, "test.gone", 2);
        assert_eq!(tree.snapshot().queues.len(), 1);
        drop((tx, rx));
        assert!(tree.snapshot().queues.is_empty());
    }
}
