//! Message search (slice 12.2; docs/02 §9.48): `messaging.search_messages`.
//!
//! - **Only what the caller can read:** the index is asked only for the
//!   channels the caller can view (SpiceDB's `LookupResources` through the
//!   access module, cached per person), narrowed by `in:`; and every
//!   result is checked again through the decision cache (fail closed) and
//!   read from Postgres before it is returned (and it must be in a
//!   channel asked for), so a channel taken away since, or a stale or
//!   broken index, never shows a message.
//! - **The words** come from the message decrypted for the reply (the
//!   index never stores them): the snippet and its highlights are made
//!   here, with the contract's matching (`search::snippet`).
//! - **Filters:** `from:` usernames (`me`: the caller), `in:` channel
//!   names among the caller's (in the workspace asked, if any), `has:`,
//!   `before:` / `after:`.
//! - **Pages** by offset (the cursor), up to [`search::RESULTS_MAX`].

use std::collections::{HashMap, HashSet};

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::search::SearchChannels;
use kizuna_contract_messaging::search::{self, MessageHit, MessageMatches, SearchMessages};
use uuid::Uuid;

use super::messages::bytes;
use super::{Error, MALFORMED, Workspaces, unavailable};
use crate::search::{Find, IndexError};

/// Channels an `in:` name is looked for among.
const IN_CANDIDATES: u32 = 50;
/// People a `from:` name is looked for among.
const FROM_CANDIDATES: u32 = 10;

fn index_error(e: IndexError) -> Error {
    match e {
        IndexError::Unavailable(why) => Error::Down(search::SEARCH_DOWN, why),
        IndexError::Rejected(why) => Error::Unavailable(why),
    }
}

impl Workspaces {
    /// The messages matching `asked` that `principal` can read, best first.
    ///
    /// # Errors
    /// `Invalid` for a malformed query, workspace or cursor; `Down`
    /// (`SEARCH_DOWN`) when the index is down or not set up; `Unavailable`
    /// when a module fails.
    pub async fn search_messages(
        &self,
        principal: Uuid,
        asked: &SearchMessages,
    ) -> Result<MessageMatches, Error> {
        let Some(index) = self.search.clone() else {
            return Err(Error::Down(search::SEARCH_DOWN, "no search index".into()));
        };
        let query = search::parse(&asked.query).map_err(|why| Error::Invalid(why.into()))?;
        let workspace = match asked.workspace_id.as_slice() {
            [] => None,
            raw => Some(Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?),
        };
        let from: u32 = match asked.cursor.as_str() {
            "" => 0,
            c => c
                .parse()
                .map_err(|_| Error::Invalid(search::BAD_CURSOR.into()))?,
        };
        let limit = match asked.limit {
            0 => search::LIMIT_DEFAULT,
            n => n.min(search::LIMIT_MAX),
        };
        let size = limit.min(search::RESULTS_MAX.saturating_sub(from));
        let viewable = self
            .access
            .viewable_channels(principal)
            .await
            .map_err(unavailable)?;
        let mut channels: Vec<Uuid> = viewable.to_vec();
        if !query.channels.is_empty() {
            let named = self
                .channels_named(principal, &query.channels, workspace)
                .await?;
            channels.retain(|c| named.contains(c));
        }
        let authors = self.people_named(principal, &query.from).await?;
        if size == 0 || channels.is_empty() || (!query.from.is_empty() && authors.is_empty()) {
            return Ok(MessageMatches::default());
        }
        // One more than asked: whether there is a next page.
        let found = index
            .find(&Find {
                query: &query,
                channels: &channels,
                authors: &authors,
                workspace,
                from,
                size: size + 1,
            })
            .await
            .map_err(index_error)?;
        let more = found.len() > size as usize && from + size < search::RESULTS_MAX;
        let found = &found[..found.len().min(size as usize)];
        // Only the channels asked, whatever the index answered.
        let asked: HashSet<Uuid> = channels.iter().copied().collect();
        let found: Vec<_> = found
            .iter()
            .filter(|f| asked.contains(&f.channel))
            .copied()
            .collect();

        // Checked again, read from Postgres, opened.
        let mut readable = HashSet::new();
        for at in found.iter().map(|f| f.stored_in()).collect::<HashSet<_>>() {
            if self
                .may_in(principal, at, ChannelPermission::View)
                .await?
                .is_some()
            {
                readable.insert(at);
            }
        }
        let wanted: Vec<(Uuid, Uuid)> = found
            .iter()
            .filter(|f| readable.contains(&f.stored_in()))
            .map(|f| (f.stored_in(), f.message))
            .collect();
        let rows = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let rows = rows.into_iter().filter(|m| !m.deleted).collect();
        let mut opened: HashMap<Vec<u8>, _> = self
            .open_all(rows)
            .await?
            .into_iter()
            .filter(|m| !m.unreadable)
            .map(|m| (m.id.clone(), m))
            .collect();
        let hits = found
            .iter()
            .filter_map(|f| {
                let message = opened.remove(f.message.as_bytes().as_slice())?;
                let text = message.body.as_ref().map(|b| b.text.as_str()).unwrap_or("");
                let (snippet, highlights) = search::snippet(text, &query);
                Some(MessageHit {
                    message: Some(message),
                    snippet,
                    highlights,
                    channel_id: bytes(f.channel),
                })
            })
            .collect();
        Ok(MessageMatches {
            hits,
            next_cursor: if more {
                (from + size).to_string()
            } else {
                String::new()
            },
        })
    }

    /// The ids of the channels the caller can see named exactly `names`
    /// (in `workspace`, if given).
    async fn channels_named(
        &self,
        principal: Uuid,
        names: &[String],
        workspace: Option<Uuid>,
    ) -> Result<HashSet<Uuid>, Error> {
        let mut out = HashSet::new();
        for name in names {
            let found = self
                .search_channels(
                    principal,
                    &SearchChannels {
                        query: name.clone(),
                        workspace_id: workspace.map(bytes).unwrap_or_default(),
                        limit: IN_CANDIDATES,
                    },
                )
                .await?;
            out.extend(
                found
                    .channels
                    .iter()
                    .filter(|c| c.name.eq_ignore_ascii_case(name))
                    .filter_map(|c| Uuid::from_slice(&c.id).ok()),
            );
        }
        Ok(out)
    }

    /// The people with the usernames `names` (`me`: the caller).
    async fn people_named(&self, principal: Uuid, names: &[String]) -> Result<Vec<Uuid>, Error> {
        let mut out = Vec::new();
        for name in names {
            if name == "me" {
                out.push(principal);
                continue;
            }
            let store = self.identity.store();
            let mut found = store
                .search_people(name, FROM_CANDIDATES, principal)
                .await
                .map_err(unavailable)?;
            // The caller isn't among those found: their own name too.
            found.extend(store.profiles(&[principal]).await.map_err(unavailable)?);
            out.extend(
                found
                    .iter()
                    .filter(|p| p.username.eq_ignore_ascii_case(name))
                    .filter_map(|p| Uuid::from_slice(&p.principal_id).ok()),
            );
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }
}

#[cfg(test)]
#[path = "message_search_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "jump_tests.rs"]
mod jump_tests;

#[cfg(test)]
#[path = "search_backfill_tests.rs"]
mod backfill_tests;

#[cfg(test)]
#[path = "relay_wake_tests.rs"]
mod relay_wake_tests;
