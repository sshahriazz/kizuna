//! The quick switcher's channels (slice 12.1; docs/02 §9.46,
//! `conversation.search_channels`): the app joins directory (the caller's
//! workspaces), conversation (the channels that could match), access
//! (which they can see) and the sidebar's listing (how each shows).
//!
//! - **Matching** is the contract's ([`search::rank`]): one statement
//!   reads the workspaces' channels whose name or topic could match (the
//!   sidebar's index bounds it to those workspaces' rows), the app ranks
//!   them.
//! - **Only what the caller can see:** each candidate, best first, is
//!   checked through the decision cache (fail closed) until the page is
//!   full, so a private channel's name never comes back to someone who
//!   can't see it, and a broad query costs a page of checks, not one per
//!   channel.
//! - **As the channel list carries it:** each workspace that has a match
//!   gets its listing (a few reads), so `joined`, `is_private` and the
//!   member count are what `fetch_channels` would say.

use std::collections::HashMap;

use futures_util::future::join_all;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::search::{self, ChannelMatches, SearchChannels};
use kizuna_module_access::{Decision, Resource};
use kizuna_module_conversation::Channel;
use kizuna_module_directory::Workspace;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// The most channels read for one query before ranking: names starting
/// with the query come first, so a broad query still finds them.
const CANDIDATES_MAX: i64 = 1_000;

impl Workspaces {
    /// The channels matching `asked`'s query that `principal` can see,
    /// best first.
    ///
    /// # Errors
    /// `Invalid` for a query too long or a malformed workspace id;
    /// `Forbidden` (`NOT_A_MEMBER`) for a workspace named that isn't
    /// theirs; `Unavailable` when a module fails.
    pub async fn search_channels(
        &self,
        principal: Uuid,
        asked: &SearchChannels,
    ) -> Result<ChannelMatches, Error> {
        let query = search::query(&asked.query).map_err(|why| Error::Invalid(why.into()))?;
        let limit = match asked.limit {
            0 => search::SEARCH_LIMIT_DEFAULT,
            n => n.min(search::SEARCH_LIMIT_MAX),
        } as usize;
        let workspaces: Vec<Workspace> = if asked.workspace_id.is_empty() {
            self.directory
                .my_workspaces(principal)
                .await
                .map_err(unavailable)?
        } else {
            let ws = Uuid::from_slice(&asked.workspace_id)
                .map_err(|_| Error::Invalid(MALFORMED.into()))?;
            vec![self.member(principal, ws).await?]
        };
        if query.is_empty() || workspaces.is_empty() {
            return Ok(ChannelMatches::default());
        }
        let ids: Vec<Uuid> = workspaces.iter().map(|w| w.id).collect();
        let found = self
            .conversation
            .search_channels(&ids, &query, CANDIDATES_MAX)
            .await
            .map_err(unavailable)?;
        let mut ranked: Vec<(u8, Channel)> = found
            .into_iter()
            .filter_map(|c| search::rank(&c.name, &c.topic, &query).map(|r| (r, c)))
            .collect();
        ranked.sort_by(|(ra, a), (rb, b)| {
            (ra, a.name.len(), &a.name, a.id).cmp(&(rb, b.name.len(), &b.name, b.id))
        });
        let seen = self
            .first_seen(principal, ranked.into_iter().map(|(_, c)| c), limit)
            .await;
        self.as_listed(principal, &workspaces, seen).await
    }

    /// The first `limit` of `ranked` that `principal` can see, with their
    /// decisions: checked a page at a time (decision cache; fail closed).
    async fn first_seen(
        &self,
        principal: Uuid,
        ranked: impl Iterator<Item = Channel>,
        limit: usize,
    ) -> Vec<(Channel, Decision)> {
        let a = self.access.authorizer();
        let ranked: Vec<Channel> = ranked.collect();
        let mut out = Vec::with_capacity(limit);
        for page in ranked.chunks(limit.max(1)) {
            let decisions = join_all(page.iter().map(|c| {
                a.decide(
                    principal,
                    Resource::Channel {
                        workspace: Some(c.workspace_id),
                        channel: c.id,
                    },
                )
            }))
            .await;
            for (c, d) in page.iter().zip(decisions) {
                if d.allows(ChannelPermission::View) && out.len() < limit {
                    out.push((c.clone(), d));
                }
            }
            if out.len() >= limit {
                break;
            }
        }
        out
    }

    /// `seen` as each workspace's channel list would carry it: one listing
    /// per workspace with a match.
    async fn as_listed(
        &self,
        principal: Uuid,
        workspaces: &[Workspace],
        seen: Vec<(Channel, Decision)>,
    ) -> Result<ChannelMatches, Error> {
        let wanted: Vec<&Workspace> = workspaces
            .iter()
            .filter(|w| seen.iter().any(|(c, _)| c.workspace_id == w.id))
            .collect();
        let listings = join_all(wanted.iter().map(|w| self.listing(principal, w))).await;
        let mut by_ws = HashMap::with_capacity(wanted.len());
        for (w, listing) in wanted.into_iter().zip(listings) {
            by_ws.insert(w.id, listing?);
        }
        Ok(ChannelMatches {
            channels: seen
                .into_iter()
                .filter_map(|(c, d)| {
                    let listing = by_ws.get(&c.workspace_id)?;
                    Some(listing.to_contract(c, d))
                })
                .collect(),
        })
    }
}

#[cfg(test)]
#[path = "channel_search_tests.rs"]
mod tests;
