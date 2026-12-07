//! Read state (slice 8.3; docs/02 §9, docs/03 §5.6, ADR 036): marking
//! read, and every conversation's position and mention count.
//!
//! - **Marks** ([`Workspaces::mark_read`]) are kept only for channels the
//!   person can see (decision cache), clamped to the channel's head, and
//!   only move forward (one statement for the batch). The caller tells the
//!   person's other sessions what moved, so read on A clears the badge on
//!   B.
//! - **Fetch** ([`Workspaces::fetch_read_states`]) answers for every
//!   channel the person sees in the asked workspaces (none named: all of
//!   theirs and their DMs, 9.1, and the threads they follow and can
//!   see, 9.4), in a fixed number of
//!   reads whatever their count: memberships, the channels and their
//!   decisions per workspace, then for all of them at once the heads, the
//!   stored states, the join positions of those never read, the person's
//!   roles, and the `@channel` / role mentions past what they read (only
//!   where the head's `last_broad_mention_seq` is past it). Nothing is
//!   written per channel: "read up to the join" is worked out, and broad
//!   mentions are counted on read.

use std::collections::{HashMap, HashSet};

use futures_util::future::join_all;
use kizuna_contract_readstate as contract;
use kizuna_module_messaging::UnreadHead;
use kizuna_module_readstate::{Mark, ReadState};
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// A channel's newest message as unread compares it: its seq and id.
pub(super) type Newest = (i64, Option<Uuid>);

/// A stored or worked-out state as the contract carries it.
fn to_contract(
    channel: Uuid,
    workspace: Option<Uuid>,
    read: i64,
    stored: Option<&ReadState>,
    extra_mentions: i64,
) -> contract::ReadState {
    let direct = stored.map_or(0, |s| i64::from(s.mention_count));
    contract::ReadState {
        channel_id: channel.as_bytes().to_vec(),
        workspace_id: workspace.map(|w| w.as_bytes().to_vec()).unwrap_or_default(),
        last_read_seq: u64::try_from(read).unwrap_or(0),
        last_read_message_id: stored
            .and_then(|s| s.last_read_message_id)
            .map(|id| id.as_bytes().to_vec())
            .unwrap_or_default(),
        mention_count: u32::try_from(direct + extra_mentions).unwrap_or(u32::MAX),
        last_mention_seq: stored.map_or(0, |s| u64::try_from(s.last_mention_seq).unwrap_or(0)),
    }
}

/// A state as stored, for the contract (its position as stored; a row
/// that only counted a mention has none yet: 0).
pub(super) fn stored_to_contract(s: &ReadState) -> contract::ReadState {
    to_contract(
        s.channel_id,
        s.workspace_id,
        s.last_read_seq.unwrap_or(0),
        Some(s),
        0,
    )
}

impl Workspaces {
    /// Moves `principal`'s read positions forward to `asked`'s marks, for
    /// the channels they can see; returns the states that moved.
    ///
    /// # Errors
    /// `Invalid` for too many marks or a malformed id; `Unavailable` when a
    /// module fails.
    pub async fn mark_read(
        &self,
        principal: Uuid,
        asked: &contract::MarkRead,
    ) -> Result<contract::ReadStates, Error> {
        if asked.marks.len() > contract::MARKS_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_MARKS.into()));
        }
        let mut wanted: Vec<(Uuid, i64)> = Vec::with_capacity(asked.marks.len());
        for m in &asked.marks {
            let channel =
                Uuid::from_slice(&m.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
            wanted.push((channel, i64::try_from(m.seq).unwrap_or(i64::MAX)));
        }
        let channels: Vec<Uuid> = wanted.iter().map(|(c, _)| *c).collect();
        let seen = self.can_see(principal, &channels).await?;
        let places = self.places(&channels).await?;
        let visible: Vec<(Uuid, i64)> = wanted
            .into_iter()
            .zip(seen)
            .filter_map(|(w, ok)| ok.then_some(w))
            .collect();
        let ids: Vec<Uuid> = visible.iter().map(|(c, _)| *c).collect();
        let heads: HashMap<Uuid, UnreadHead> = self
            .messaging
            .unread_heads(&ids)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.channel_id, h))
            .collect();
        // Clamped to the head: never past the last message.
        let marks: Vec<Mark> = visible
            .into_iter()
            .filter_map(|(c, seq)| {
                let head = heads.get(&c)?;
                Some(Mark {
                    channel: c,
                    workspace: places.get(&c).and_then(|p| p.workspace()),
                    seq: seq.min(head.last_message_seq),
                    message_id: (seq >= head.last_message_seq)
                        .then_some(head.last_message_id)
                        .flatten(),
                })
            })
            .filter(|m| m.seq > 0)
            .collect();
        let moved = self
            .readstate
            .mark(principal, &marks)
            .await
            .map_err(unavailable)?;
        Ok(contract::ReadStates {
            states: moved.iter().map(stored_to_contract).collect(),
        })
    }

    /// Every channel `principal` sees in the asked workspaces (none named:
    /// all of theirs), with where they have read and their mention counts.
    ///
    /// # Errors
    /// `Invalid` for too many workspaces or a malformed id; `Unavailable`
    /// when a module fails.
    pub async fn fetch_read_states(
        &self,
        principal: Uuid,
        asked: &contract::FetchReadStates,
    ) -> Result<contract::ReadStates, Error> {
        if asked.workspace_ids.len() > contract::WORKSPACES_MAX {
            return Err(Error::Invalid(MALFORMED.into()));
        }
        let mut only = HashSet::with_capacity(asked.workspace_ids.len());
        for raw in &asked.workspace_ids {
            only.insert(Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?);
        }
        let workspaces: Vec<_> = self
            .directory
            .my_workspaces(principal)
            .await
            .map_err(unavailable)?
            .into_iter()
            .filter(|w| only.is_empty() || only.contains(&w.id))
            .collect();
        // The channels each sidebar lists (5.2: a team's joined ones, a
        // community's not hidden).
        let seen = join_all(
            workspaces
                .iter()
                .map(|w| self.unread_channels(principal, w)),
        )
        .await;
        let mine: Vec<(Uuid, i64)> = workspaces.iter().map(|w| (w.id, w.joined_at_ms)).collect();
        // (channel, workspace (none: a DM), joined)
        let mut channels: Vec<(Uuid, Option<Uuid>, i64)> = Vec::new();
        for (&(ws, joined), list) in mine.iter().zip(seen) {
            channels.extend(list?.into_iter().map(|c| (c.id, Some(ws), joined)));
        }
        // No workspace named: the person's DMs too, read from when they
        // were added (9.1).
        if only.is_empty() {
            let dms = self
                .conversation
                .dms_of(principal)
                .await
                .map_err(unavailable)?;
            channels.extend(dms.into_iter().map(|d| (d.channel, None, d.joined_at_ms)));
        }
        // The threads they follow and see (9.4), read from when they began
        // following: the asked workspaces' (and the DMs' with none asked).
        let followed = self.followed_seen(principal, None).await?;
        channels.extend(
            followed
                .into_iter()
                .filter(|f| match f.thread.workspace {
                    Some(ws) => mine.iter().any(|(w, _)| *w == ws),
                    None => only.is_empty(),
                })
                .map(|f| (f.thread.id, f.thread.workspace, f.since_ms)),
        );
        let ids: Vec<Uuid> = channels.iter().map(|c| c.0).collect();
        let workspaces: Vec<Uuid> = mine.iter().map(|(ws, _)| *ws).collect();
        let (heads, stored, roles) = tokio::join!(
            self.messaging.unread_heads(&ids),
            self.readstate.states(principal, &ids),
            self.access.store().roles_of(principal, &workspaces),
        );
        let heads: HashMap<Uuid, UnreadHead> = heads
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.channel_id, h))
            .collect();
        let stored: HashMap<Uuid, ReadState> = stored
            .map_err(unavailable)?
            .into_iter()
            .map(|s| (s.channel_id, s))
            .collect();
        let roles = roles.map_err(unavailable)?;

        let newest: HashMap<Uuid, Newest> = heads
            .iter()
            .map(|(c, h)| (*c, (h.last_message_seq, h.last_message_id)))
            .collect();
        let joined: Vec<(Uuid, i64)> = channels.iter().map(|&(c, _, j)| (c, j)).collect();
        let read = self.read_positions(&joined, &newest, &stored).await?;
        let read_of = |c: &Uuid| -> i64 { read.get(c).copied().unwrap_or(0) };

        // @channel and role mentions past what they read, counted now.
        let broad_after: Vec<(Uuid, i64)> = channels
            .iter()
            .filter_map(|(c, _, _)| {
                let read = read_of(c);
                (heads.get(c)?.last_broad_mention_seq > read).then_some((*c, read))
            })
            .collect();
        let broad = self
            .messaging
            .broad_mentions(&broad_after, &roles, principal)
            .await
            .map_err(unavailable)?;

        Ok(contract::ReadStates {
            states: channels
                .iter()
                .map(|(c, ws, _)| {
                    to_contract(
                        *c,
                        *ws,
                        read_of(c),
                        stored.get(c),
                        broad.get(c).copied().unwrap_or(0),
                    )
                })
                .collect(),
        })
    }
}

impl Workspaces {
    /// Where `principal` has read each of `channels` (with when they
    /// joined it, ms), given the channels' `newest` messages and their
    /// `stored` states: as stored; never read, where they joined when a
    /// message came since (one read for all); else the head.
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn read_positions(
        &self,
        channels: &[(Uuid, i64)],
        newest: &HashMap<Uuid, Newest>,
        stored: &HashMap<Uuid, ReadState>,
    ) -> Result<HashMap<Uuid, i64>, Error> {
        let never_read = |c: &Uuid| stored.get(c).and_then(|s| s.last_read_seq).is_none();
        let since_join: Vec<(Uuid, i64)> = channels
            .iter()
            .filter(|(c, _)| never_read(c))
            .filter_map(|&(c, joined)| {
                let last = newest.get(&c)?.1.map(super::messages::created_ms)?;
                (last > joined).then_some((c, joined))
            })
            .collect();
        let at_join = self
            .messaging
            .seqs_at(&since_join)
            .await
            .map_err(unavailable)?;
        let joined_unread: HashSet<Uuid> = since_join.iter().map(|(c, _)| *c).collect();
        Ok(channels
            .iter()
            .map(|(c, _)| {
                let read = match stored.get(c).and_then(|s| s.last_read_seq) {
                    Some(seq) => seq,
                    None if joined_unread.contains(c) => at_join.get(c).copied().unwrap_or(0),
                    None => newest.get(c).map_or(0, |n| n.0),
                };
                (*c, read)
            })
            .collect())
    }
}

#[cfg(test)]
#[path = "unread_tests.rs"]
mod unread_tests;
