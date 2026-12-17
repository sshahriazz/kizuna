//! The DM list as kept (S8, for O5): the person's DMs and groups, newest
//! activity first, each with the others in it and its newest message's
//! preview, so the list and the sidebar's DMs open at once.

use kizuna_client_core::backend::conversation::limits::DMS_PAGE_MAX;
use kizuna_client_core::backend::{Dm, LastMessage};
use serde::{Deserialize, Serialize};

use super::record::{id, parse, parse_all};

/// The most DMs kept: the server's longest page (the rest come back with
/// the first connection's fetch).
pub(super) const DMS_KEPT: usize = DMS_PAGE_MAX as usize;

#[derive(Serialize, Deserialize)]
pub(super) struct DmValue {
    channel: String,
    with: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_by: Option<String>,
    created_ms: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    last_seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<LastValue>,
    activity_ms: i64,
    group: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
}

#[derive(Serialize, Deserialize)]
struct LastValue {
    id: String,
    author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    at_ms: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unreadable: bool,
}

/// serde's `skip_serializing_if` takes a reference.
fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// `list` as kept: its first [`DMS_KEPT`].
pub(super) fn encode(list: &[Dm]) -> Vec<DmValue> {
    list.iter().take(DMS_KEPT).map(encode_dm).collect()
}

fn encode_dm(dm: &Dm) -> DmValue {
    DmValue {
        channel: id(dm.channel),
        with: dm.participants.iter().map(|p| id(*p)).collect(),
        created_by: dm.created_by.map(id),
        created_ms: dm.created_at_ms,
        last_seq: dm.last_seq,
        last: dm.last_message.as_ref().map(|m| LastValue {
            id: id(m.id),
            author: id(m.author),
            text: m.text.clone(),
            at_ms: m.created_at_ms,
            unreadable: m.unreadable,
        }),
        activity_ms: dm.activity_ms,
        group: dm.group,
        name: dm.name.clone(),
    }
}

/// The list kept in `values`.
///
/// # Errors
/// An id isn't one, or there are more than were ever kept.
pub(super) fn decode(values: Vec<DmValue>) -> Result<Vec<Dm>, String> {
    if values.len() > DMS_KEPT {
        return Err(format!("{} DMs, past the most kept", values.len()));
    }
    values.into_iter().map(decode_dm).collect()
}

fn decode_dm(v: DmValue) -> Result<Dm, String> {
    Ok(Dm {
        channel: parse(&v.channel, "a DM")?,
        participants: parse_all(&v.with, "a DM's person")?,
        created_by: v
            .created_by
            .map(|p| parse(&p, "a DM's maker"))
            .transpose()?,
        created_at_ms: v.created_ms,
        last_seq: v.last_seq,
        last_message: v
            .last
            .map(|m| {
                Ok::<_, String>(LastMessage {
                    id: parse(&m.id, "a DM's last message")?,
                    author: parse(&m.author, "a DM's last author")?,
                    text: m.text,
                    created_at_ms: m.at_ms,
                    unreadable: m.unreadable,
                })
            })
            .transpose()?,
        activity_ms: v.activity_ms,
        group: v.group,
        name: v.name,
    })
}
