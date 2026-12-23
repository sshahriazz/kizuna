//! The snapshots as bytes in [`Table::Snapshots`], in the engine's layout
//! [`crate::kept_outbox::FORMAT`] (the store never looks inside).
//!
//! - **Keys:** the signed-in person's id (16 bytes), then what it is: `r`
//!   the rail, `o` the channels opened (most recent first), `d` the DM
//!   list (newest activity first), `s` the recent searches (newest first),
//!   `c` and a
//!   workspace's id its channels, `w` and a channel's id its window's
//!   page. A person's sort together; another person's never match.
//! - **Retired layouts.** A window kept as `m` (before messages kept
//!   their files) would show messages without their attachments: it is
//!   deleted unread, quietly, and the channel's page comes from the
//!   server as if never kept ([`RETIRED`]).
//! - **Values:** JSON (`serde_json`, as the outbox's), ids as their UUID
//!   text. Read back, each is checked (ids, the page's order and size);
//!   one that isn't right is damaged: dropped, never shown.

use kizuna_client_core::backend::{
    ChannelId, Dm, History, Id, Workspace, WorkspaceChannels, WorkspaceId,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{directory, dms, message};
use crate::kept_outbox::json_error;
use crate::local_store::{Batch, Entry, Table};

/// The most a kept value may be (a page of the longest messages fits
/// well within it); past it, it is damaged, and isn't written.
const VALUE_MAX: usize = 16 * 1024 * 1024;

/// The kinds of key older builds wrote whose values this one doesn't
/// read whole: `m`, a window whose messages lacked their files.
pub(super) const RETIRED: &[u8] = b"m";

/// A person's id: the first 16 bytes of each key.
pub(super) type Owner = [u8; 16];

/// What a key names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part {
    /// The person's workspaces, in rail order.
    Rail,
    /// The channels opened, most recent first.
    Opened,
    /// The person's DMs and groups, newest activity first.
    Dms,
    /// What the person searched for lately, newest first.
    Searches,
    /// A workspace's channels and categories.
    Channels(WorkspaceId),
    /// A channel's window: its newest page.
    Window(ChannelId),
}

/// `owner`'s key for `part`.
pub(super) fn key(owner: &Owner, part: Part) -> Vec<u8> {
    let mut key = Vec::with_capacity(33);
    key.extend_from_slice(owner);
    match part {
        Part::Rail => key.push(b'r'),
        Part::Opened => key.push(b'o'),
        Part::Dms => key.push(b'd'),
        Part::Searches => key.push(b's'),
        Part::Channels(w) => {
            key.push(b'c');
            key.extend_from_slice(w.as_bytes());
        }
        Part::Window(c) => {
            key.push(b'w');
            key.extend_from_slice(c.as_bytes());
        }
    }
    key
}

/// What `key` names, if it is one of `owner`'s.
pub(super) fn part_of(key: &[u8], owner: &Owner) -> Option<Part> {
    let rest = key.strip_prefix(owner.as_slice())?;
    let (kind, named) = rest.split_first()?;
    match kind {
        b'r' if named.is_empty() => Some(Part::Rail),
        b'o' if named.is_empty() => Some(Part::Opened),
        b'd' if named.is_empty() => Some(Part::Dms),
        b's' if named.is_empty() => Some(Part::Searches),
        b'c' => Id::from_wire(named).ok().map(Part::Channels),
        b'w' => Id::from_wire(named).ok().map(Part::Window),
        _ => None,
    }
}

/// An id as kept.
pub(super) fn id<T>(id: Id<T>) -> String {
    id.to_string()
}

/// The id in `text`; `what` names it in the error.
pub(super) fn parse<T>(text: &str, what: &str) -> Result<Id<T>, String> {
    Id::parse(text).map_err(|_| format!("{what}'s id"))
}

pub(super) fn parse_all<T>(texts: &[String], what: &str) -> Result<Vec<Id<T>>, String> {
    texts.iter().map(|t| parse(t, what)).collect()
}

/// What an earlier run kept for the person, read back.
#[derive(Default)]
pub(super) struct Kept {
    pub(super) rail: Option<Vec<Workspace>>,
    pub(super) opened: Vec<ChannelId>,
    pub(super) dms: Option<Vec<Dm>>,
    pub(super) searches: Vec<String>,
    pub(super) channels: Vec<WorkspaceChannels>,
    pub(super) pages: Vec<(ChannelId, History)>,
    /// The windows kept with their marks (every one known, G37).
    pub(super) marked: Vec<ChannelId>,
    /// Kept for someone else (deleted unread).
    pub(super) others: usize,
    /// What couldn't be read, for the log (deleted).
    pub(super) damaged: Vec<String>,
}

/// `owner`'s snapshots among `entries`; the rest (another person's, or
/// damaged) deleted in `batch`.
pub(super) fn read(entries: Vec<Entry>, owner: &Owner, batch: &mut Batch) -> Kept {
    let mut kept = Kept::default();
    for entry in entries {
        let retired = entry
            .key
            .strip_prefix(owner.as_slice())
            .and_then(<[u8]>::first)
            .is_some_and(|kind| RETIRED.contains(kind));
        if retired {
            batch.delete(Table::Snapshots, entry.key);
            continue;
        }
        let Some(part) = part_of(&entry.key, owner) else {
            kept.others += 1;
            batch.delete(Table::Snapshots, entry.key);
            continue;
        };
        if let Err(why) = take(&mut kept, part, &entry.value) {
            kept.damaged.push(why);
            batch.delete(Table::Snapshots, entry.key);
        }
    }
    kept
}

fn take(kept: &mut Kept, part: Part, value: &[u8]) -> Result<(), String> {
    match part {
        Part::Rail => {
            let list: Vec<directory::WorkspaceValue> = json(value)?;
            let list = list.into_iter().map(directory::decode_workspace);
            kept.rail = Some(list.collect::<Result<_, _>>()?);
        }
        Part::Opened => {
            let opened: Vec<String> = json(value)?;
            kept.opened = parse_all(&opened, "an opened channel")?;
        }
        Part::Dms => {
            let list: Vec<dms::DmValue> = json(value)?;
            kept.dms = Some(dms::decode(list)?);
        }
        Part::Searches => kept.searches = json(value)?,
        Part::Channels(w) => kept
            .channels
            .push(directory::decode_channels(w, json(value)?)?),
        Part::Window(c) => {
            let (page, marked) = message::decode(c, json(value)?)?;
            if marked {
                kept.marked.push(c);
            }
            kept.pages.push((c, page));
        }
    }
    Ok(())
}

fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > VALUE_MAX {
        return Err(format!("{} bytes, past the most kept", bytes.len()));
    }
    serde_json::from_slice(bytes).map_err(|e| format!("not what was written ({})", json_error(&e)))
}

/// `value` as bytes, unless it is past [`VALUE_MAX`].
///
/// # Errors
/// Too big, or not written.
pub(super) fn bytes(value: &impl Serialize) -> Result<Vec<u8>, String> {
    let bytes =
        serde_json::to_vec(value).map_err(|e| format!("not written ({})", json_error(&e)))?;
    if bytes.len() > VALUE_MAX {
        return Err(format!("{} bytes, past the most kept", bytes.len()));
    }
    Ok(bytes)
}
