//! Writing the snapshots (G85): what each part holds now is copied on the
//! caller's thread (cheap: the stores' values, cloned), and turned into
//! the batch (encoded, the JSON made) where the store makes it
//! ([`LocalStore::apply_made`]): the desktop's does that, and the write,
//! on a thread of its own, so a busy window's 2 MB never holds up a frame.
//! A part that can't be encoded is deleted instead, and said in the log.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{ChannelId, Dm, History, Workspace, WorkspaceChannels};

use super::record::{self, Owner, Part};
use super::{directory, dms, message};
use crate::Engine;
use crate::local_store::{Made, Table};

#[cfg(doc)]
use crate::local_store::LocalStore;

/// One part as it is now, copied: what its record is made from.
enum Source {
    Rail(Vec<Workspace>),
    Opened(Vec<ChannelId>),
    /// `None`: nobody's DMs (the record goes).
    Dms(Option<Vec<Dm>>),
    Searches(Vec<String>),
    Channels(Option<WorkspaceChannels>),
    /// The page, and whether its marks are kept (every one known).
    Window(Option<(History, bool)>),
}

impl Engine {
    /// Writes `parts` as they are now, in one batch.
    pub(super) fn write_snapshots(&mut self, parts: BTreeSet<Part>) {
        self.snapshots.due = None;
        let Some(owner) = self.local_owner() else {
            return;
        };
        let mut sources = Vec::with_capacity(parts.len());
        for part in parts {
            let source = match part {
                Part::Rail => Source::Rail(self.workspaces.list().to_vec()),
                Part::Opened => Source::Opened(self.messages.opened_channels().to_vec()),
                Part::Dms => {
                    let list = self.dms.list();
                    Source::Dms((!list.is_empty()).then(|| list.to_vec()))
                }
                Part::Searches => Source::Searches(self.recent_searches.list().to_vec()),
                Part::Channels(w) => Source::Channels(self.channels.get(w).cloned()),
                Part::Window(c) => match self.messages.snapshot(c) {
                    Some(mut page) => {
                        let marks = self.saved.marks().known_among(&page.messages);
                        let marked = marks.is_some();
                        page.saved = marks.unwrap_or_default();
                        Source::Window(Some((page, marked)))
                    }
                    // Scrolled back: what was kept stays.
                    None if self.messages.window(c).is_some() => continue,
                    None => Source::Window(None),
                },
            };
            sources.push((part, source));
        }
        if sources.is_empty() {
            return;
        }
        self.apply_local_made(Box::new(move || made(&owner, sources)));
    }
}

/// The batch `sources` make for `owner`, and what couldn't be kept.
fn made(owner: &Owner, sources: Vec<(Part, Source)>) -> Made {
    let mut made = Made::default();
    for (part, source) in sources {
        let key = record::key(owner, part);
        let value = match source {
            Source::Rail(list) => Some(record::bytes(
                &list
                    .iter()
                    .map(directory::encode_workspace)
                    .collect::<Vec<_>>(),
            )),
            Source::Opened(opened) => Some(record::bytes(
                &opened.iter().map(|c| record::id(*c)).collect::<Vec<_>>(),
            )),
            Source::Dms(list) => list.map(|list| record::bytes(&dms::encode(&list))),
            Source::Searches(list) => (!list.is_empty()).then(|| record::bytes(&list)),
            Source::Channels(list) => {
                list.map(|list| record::bytes(&directory::encode_channels(&list)))
            }
            Source::Window(page) => {
                page.map(|(page, marked)| record::bytes(&message::encode(&page, marked)))
            }
        };
        put(&mut made, key, value);
    }
    made
}

/// `key` kept as `value`, or deleted (nothing to keep, or it couldn't be
/// encoded: said).
fn put(made: &mut Made, key: Vec<u8>, value: Option<Result<Vec<u8>, String>>) {
    match value {
        Some(Ok(value)) => {
            made.batch.put(Table::Snapshots, key, value);
        }
        Some(Err(why)) => {
            made.warnings.push(format!("one isn't kept ({why})"));
            made.batch.delete(Table::Snapshots, key);
        }
        None => {
            made.batch.delete(Table::Snapshots, key);
        }
    }
}
