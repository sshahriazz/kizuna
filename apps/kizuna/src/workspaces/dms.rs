//! Direct messages (slice 9.1; docs/02 §9.9, docs/03 §5.4): opening a DM
//! and the DM list. Its messages go through the same paths as a channel's
//! (subscribe, send, history, read state); [`super::messages`]'s places
//! say a channel is a DM, and sending seals with the author's personal
//! key.
//!
//! - **Who:** you can open a DM with anyone you share a workspace with (an
//!   unknown id gets the same answer); once open, both keep it, and it is
//!   theirs to talk in (blocking comes with 10.x).
//! - **Opening** ([`Workspaces::open_dm`]) is one transaction: the pair,
//!   the channel and its two participants (conversation), and their
//!   `participant` relationships in the authz outbox with the DM as the
//!   aggregate. Opening it again gives the same DM.
//! - **The list** ([`Workspaces::fetch_dms`]): the person's DMs
//!   (conversation), their heads (messaging), names to filter by
//!   (identity), newest activity first, and the page's last messages
//!   opened in one batch. A DM someone else opened shows once it has a
//!   message, as in Slack and Discord.

use std::collections::{HashMap, HashSet};

use kizuna_contract_access::screening;
use kizuna_contract_conversation as conv;
use kizuna_contract_conversation::group_dms::{GROUP_DM_PEOPLE_MAX, TOO_MANY_PEOPLE};
use kizuna_module_access::{Change, outbox};
use kizuna_module_conversation::{Conversation, Dm};
use kizuna_module_messaging::UnreadHead;
use uuid::Uuid;

use super::messages::{bytes, created_ms};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// One row of the list: when it was last active, the DM, its head.
struct Row {
    activity_ms: i64,
    dm: Dm,
    head: Option<UnreadHead>,
}

/// An opened message as a list row's preview (the DM list's last
/// message, the threads inbox's root).
pub(super) fn last_message(m: kizuna_contract_messaging::ChatMessage) -> conv::LastMessage {
    conv::LastMessage {
        id: m.id,
        author_id: m.author_id,
        text: m.body.map(|b| b.text).unwrap_or_default(),
        created_at_ms: m.created_at_ms,
        unreadable: m.unreadable,
    }
}

fn to_contract(row: &Row, last: Option<conv::LastMessage>) -> conv::Dm {
    conv::Dm {
        channel_id: bytes(row.dm.channel),
        participant_ids: row.dm.others.iter().map(|p| bytes(*p)).collect(),
        created_by: bytes(row.dm.created_by),
        created_at_ms: row.dm.created_at_ms,
        last_seq: row
            .head
            .as_ref()
            .map_or(0, |h| u64::try_from(h.last_message_seq).unwrap_or(0)),
        last_message: last,
        activity_ms: row.activity_ms,
        group: row.dm.group,
        name: row.dm.name.clone().unwrap_or_default(),
    }
}

impl Workspaces {
    /// The DM of `principal` and the person `asked` names, or the group
    /// DM of them and the people it names (9.2), made if there is none.
    ///
    /// # Errors
    /// `Invalid` (`ONE_PERSON`) for nobody but themselves, more than a
    /// group holds, or a malformed id; `Forbidden` (`CANT_DM`) when one of
    /// them shares no workspace with the caller; `Unavailable` when a
    /// module fails.
    pub async fn open_dm(&self, principal: Uuid, asked: &conv::OpenDm) -> Result<conv::Dm, Error> {
        let others = self
            .people_to_message(principal, &asked.principal_ids, conv::ONE_PERSON)
            .await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let opened = match others.as_slice() {
            [other] => Conversation::open_dm_in(&mut tx, principal, *other).await,
            _ => Conversation::open_group_in(&mut tx, principal, &others).await,
        }
        .map_err(unavailable)?;
        let pending = if opened.made {
            let changes: Vec<Change> = opened.facts.into_iter().map(Change::touch).collect();
            Some(
                outbox::record(&mut tx, opened.dm.channel, &changes)
                    .await
                    .map_err(unavailable)?,
            )
        } else {
            None
        };
        tx.commit().await.map_err(unavailable)?;
        if let Some(pending) = &pending {
            self.access.committed(pending);
            tracing::info!(channel = %opened.dm.channel, by = %principal, "DM opened");
        }
        self.dm_as_seen(opened.dm).await
    }

    /// `dm` for the wire, with its head and last message.
    pub(super) async fn dm_as_seen(&self, dm: Dm) -> Result<conv::Dm, Error> {
        let mut dms = self.rows(vec![dm]).await?;
        let row = dms
            .pop()
            .ok_or_else(|| Error::Unavailable("the DM went".into()))?;
        let last = self.last_messages(std::slice::from_ref(&row)).await?;
        Ok(to_contract(&row, last.get(&row.dm.channel).cloned()))
    }

    /// `asked` as people `principal` may message (each once, not
    /// themselves, all sharing a workspace with them), at most a group's
    /// worth.
    ///
    /// # Errors
    /// `Invalid` (`nobody`) when none are left, or past a group's size, or
    /// for a malformed id; `Forbidden` (`CANT_DM`) when one shares no
    /// workspace with them; `Unavailable` when directory fails.
    pub(super) async fn people_to_message(
        &self,
        principal: Uuid,
        asked: &[Vec<u8>],
        nobody: &str,
    ) -> Result<Vec<Uuid>, Error> {
        let mut people = super::profiles::distinct(asked, (GROUP_DM_PEOPLE_MAX, TOO_MANY_PEOPLE))?;
        people.retain(|p| *p != principal);
        if people.is_empty() {
            return Err(Error::Invalid(nobody.into()));
        }
        if people.len() >= GROUP_DM_PEOPLE_MAX {
            return Err(Error::Invalid(TOO_MANY_PEOPLE.into()));
        }
        // Workspaces where the caller hasn't agreed to the rules yet don't
        // count (10.6).
        let waiting = self
            .access
            .store()
            .awaiting_rules(principal)
            .await
            .map_err(unavailable)?;
        let shared = self
            .directory
            .co_members_except(principal, &people, &waiting)
            .await
            .map_err(unavailable)?;
        if people.iter().any(|p| !shared.contains(p)) {
            // Shared only where they still have to agree: say so.
            if !waiting.is_empty() {
                let anywhere = self
                    .directory
                    .co_members(principal, &people)
                    .await
                    .map_err(unavailable)?;
                if people.iter().all(|p| anywhere.contains(p)) {
                    return Err(Error::Forbidden(screening::AGREE_BEFORE_DM));
                }
            }
            return Err(Error::Forbidden(conv::CANT_DM));
        }
        Ok(people)
    }

    /// `dms` with their heads and activity.
    async fn rows(&self, dms: Vec<Dm>) -> Result<Vec<Row>, Error> {
        let ids: Vec<Uuid> = dms.iter().map(|d| d.channel).collect();
        let mut heads: HashMap<Uuid, UnreadHead> = self
            .messaging
            .unread_heads(&ids)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.channel_id, h))
            .collect();
        Ok(dms
            .into_iter()
            .map(|dm| {
                let head = heads.remove(&dm.channel);
                let activity_ms = head
                    .as_ref()
                    .and_then(|h| h.last_message_id)
                    .map_or(dm.created_at_ms, created_ms);
                Row {
                    activity_ms,
                    dm,
                    head,
                }
            })
            .collect())
    }

    /// The last message of each of `rows` that has one, opened, by
    /// channel: one read and one batch of keys for all.
    async fn last_messages(&self, rows: &[Row]) -> Result<HashMap<Uuid, conv::LastMessage>, Error> {
        let wanted: Vec<(Uuid, Uuid)> = rows
            .iter()
            .filter_map(|r| Some((r.dm.channel, r.head.as_ref()?.last_message_id?)))
            .collect();
        let stored = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let opened = self.open_all(stored).await?;
        Ok(opened
            .into_iter()
            .filter_map(|m| Some((Uuid::from_slice(&m.channel_id).ok()?, last_message(m))))
            .collect())
    }

    /// `principal`'s DMs, newest activity first, a page at a time; those
    /// someone else opened only once they have a message.
    ///
    /// # Errors
    /// `Invalid` for a query too long or a malformed cursor;
    /// `Unavailable` when a module fails.
    pub async fn fetch_dms(
        &self,
        principal: Uuid,
        asked: &conv::FetchDms,
    ) -> Result<conv::Dms, Error> {
        let query = asked.query.trim();
        if query.chars().count() > conv::DM_QUERY_MAX {
            return Err(Error::Invalid(conv::DM_QUERY_TOO_LONG.into()));
        }
        let limit = match asked.limit {
            0 => conv::DMS_PAGE_DEFAULT,
            n => n.min(conv::DMS_PAGE_MAX),
        } as usize;
        let after = if asked.after_channel_id.is_empty() {
            None
        } else {
            let id = Uuid::from_slice(&asked.after_channel_id)
                .map_err(|_| Error::Invalid(MALFORMED.into()))?;
            Some((asked.after_activity_ms, id))
        };
        let dms = self
            .conversation
            .dms_of(principal)
            .await
            .map_err(unavailable)?;
        let mut rows: Vec<Row> = self
            .rows(dms)
            .await?
            .into_iter()
            .filter(|r| {
                r.dm.created_by == principal
                    || r.head.as_ref().is_some_and(|h| h.last_message_id.is_some())
            })
            .collect();
        if !query.is_empty() {
            let others: Vec<Uuid> = rows
                .iter()
                .flat_map(|r| r.dm.others.iter().copied())
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            let found = self
                .identity
                .store()
                .find_among(
                    &others,
                    query,
                    0,
                    u32::try_from(others.len()).unwrap_or(u32::MAX),
                )
                .await
                .map_err(unavailable)?;
            let hit: HashSet<Vec<u8>> =
                found.profiles.into_iter().map(|p| p.principal_id).collect();
            // A group is found by its name too (the quick switcher, 12.1).
            let lower = query.to_lowercase();
            let named = |name: &Option<String>| {
                name.as_deref().is_some_and(|n| {
                    let n = n.to_lowercase();
                    n.starts_with(&lower)
                        || n.split(|c: char| !c.is_alphanumeric())
                            .any(|w| w.starts_with(&lower))
                })
            };
            rows.retain(|r| {
                named(&r.dm.name) || r.dm.others.iter().any(|o| hit.contains(&bytes(*o)))
            });
        }
        let key = |r: &Row| (r.activity_ms, r.dm.channel);
        rows.sort_unstable_by_key(|r| std::cmp::Reverse(key(r)));
        if let Some(after) = after {
            rows.retain(|r| key(r) < after);
        }
        let more = rows.len() > limit;
        rows.truncate(limit);
        let mut last = self.last_messages(&rows).await?;
        Ok(conv::Dms {
            dms: rows
                .iter()
                .map(|r| to_contract(r, last.remove(&r.dm.channel)))
                .collect(),
            more,
        })
    }
}

#[cfg(test)]
#[path = "dms_tests.rs"]
mod dms_tests;
