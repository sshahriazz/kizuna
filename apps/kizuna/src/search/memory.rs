//! An in-memory message index for tests: the port's behaviour (versions,
//! filters, typo-tolerant words and phrases as the contract matches them)
//! without OpenSearch. `leaky` ignores the channel filter, as a broken
//! index would, to show the search checks every result itself.

use std::collections::HashMap;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use kizuna_contract_messaging::search;
use uuid::Uuid;

use super::{Change, Doc, Find, Found, IndexError, MessageIndex};

#[derive(Default)]
pub struct Memory {
    docs: Mutex<HashMap<Uuid, Doc>>,
    /// Versions of removed messages (an older put doesn't bring one back).
    removed: Mutex<HashMap<Uuid, i64>>,
    /// What the last search ranked higher: (own channels, contacts).
    boosts: Mutex<(Vec<Uuid>, Vec<Uuid>)>,
    leaky: bool,
}

impl Memory {
    /// One that ignores the channel filter.
    #[must_use]
    pub fn leaky() -> Self {
        Self {
            leaky: true,
            ..Self::default()
        }
    }

    /// The document of message `id`, if indexed.
    pub fn doc(&self, id: Uuid) -> Option<Doc> {
        self.docs.lock().unwrap().get(&id).cloned()
    }

    pub fn len(&self) -> usize {
        self.docs.lock().unwrap().len()
    }

    /// The channels and people the last search asked to rank higher
    /// (this index keeps its newest-first order).
    pub fn last_boosts(&self) -> (Vec<Uuid>, Vec<Uuid>) {
        self.boosts.lock().unwrap().clone()
    }

    fn matches(doc: &Doc, f: &Find<'_>) -> bool {
        let q = f.query;
        let words = search::words(&doc.body);
        f.channels.contains(&doc.channel)
            && (f.authors.is_empty() || f.authors.contains(&doc.author))
            && f.workspace.is_none_or(|w| doc.workspace == Some(w))
            && q.has.iter().all(|h| doc.has.contains(h))
            && q.after_ms.is_none_or(|a| doc.created_at_ms >= a)
            && q.before_ms.is_none_or(|b| doc.created_at_ms < b)
            && q.words
                .iter()
                .all(|t| words.iter().any(|w| search::matches(w, t)))
            && q.phrases
                .iter()
                .all(|p| words.windows(p.len()).any(|at| at == p.as_slice()))
    }
}

impl Memory {
    fn put(&self, doc: &Doc) {
        let gone = self.removed.lock().unwrap().get(&doc.message).copied();
        let mut docs = self.docs.lock().unwrap();
        let newer = docs
            .get(&doc.message)
            .map(|d| d.version)
            .into_iter()
            .chain(gone)
            .any(|v| v > doc.version);
        if !newer {
            docs.insert(doc.message, doc.clone());
        }
    }

    fn remove(&self, id: Uuid, version: i64) {
        let mut docs = self.docs.lock().unwrap();
        if docs.get(&id).is_none_or(|d| d.version <= version) {
            docs.remove(&id);
            self.removed.lock().unwrap().insert(id, version);
        }
    }
}

impl MessageIndex for Memory {
    fn ensure(&self) -> BoxFuture<'_, Result<(), IndexError>> {
        Box::pin(async { Ok(()) })
    }

    fn write_all<'a>(&'a self, changes: &'a [Change]) -> BoxFuture<'a, Result<(), IndexError>> {
        Box::pin(async move {
            for change in changes {
                match change {
                    Change::Put(doc) => self.put(doc),
                    Change::Remove { id, version } => self.remove(*id, *version),
                }
            }
            Ok(())
        })
    }

    fn remove_by_author(&self, author: Uuid) -> BoxFuture<'_, Result<(), IndexError>> {
        Box::pin(async move {
            let mut docs = self.docs.lock().unwrap();
            let theirs: Vec<(Uuid, i64)> = docs
                .values()
                .filter(|d| d.author == author)
                .map(|d| (d.message, d.version))
                .collect();
            let mut removed = self.removed.lock().unwrap();
            for (id, version) in theirs {
                docs.remove(&id);
                removed.insert(id, version);
            }
            Ok(())
        })
    }

    fn find<'a>(&'a self, f: &'a Find<'a>) -> BoxFuture<'a, Result<Vec<Found>, IndexError>> {
        Box::pin(async move {
            *self.boosts.lock().unwrap() = (f.boost_channels.to_vec(), f.boost_authors.to_vec());
            // Leaky: as if every channel had been asked for.
            let channels: Vec<Uuid> = if self.leaky {
                self.docs
                    .lock()
                    .unwrap()
                    .values()
                    .map(|d| d.channel)
                    .collect()
            } else {
                f.channels.to_vec()
            };
            let f = &Find {
                channels: &channels,
                ..f.clone()
            };
            let mut hits: Vec<Doc> = self
                .docs
                .lock()
                .unwrap()
                .values()
                .filter(|d| Self::matches(d, f))
                .cloned()
                .collect();
            hits.sort_by_key(|d| (std::cmp::Reverse(d.created_at_ms), d.message));
            Ok(hits
                .into_iter()
                .skip(f.from as usize)
                .take(f.size as usize)
                .map(|d| Found {
                    message: d.message,
                    channel: d.channel,
                    thread: d.thread,
                })
                .collect())
        })
    }
}
