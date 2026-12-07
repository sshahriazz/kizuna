//! A channel's details (slice 5.4: `conversation.fetch_channel_details`):
//! the right panel's About. The app joins conversation (the channel, a
//! team channel's joined members), access (who may manage it, a private
//! channel's people) and identity (its creator's name).
//!
//! - Needs to see the channel; else "no such channel" (one answer).
//! - The channel is as the caller's sidebar has it ([`super::joining`]).
//! - Who is in it: everyone in the workspace (the default channel, a
//!   community's public channels), else a private channel's people or a
//!   team channel's joined members, at most `DETAILS_MEMBERS_MAX` (the
//!   channel's `member_count` is the whole number).
//! - Slow mode's wait (10.4): when the caller may post again.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::ChannelList;
use kizuna_contract_conversation::details::{self as contract, DETAILS_MEMBERS_MAX};
use uuid::Uuid;

use super::{Error, Workspaces, channel_list, unavailable};

impl Workspaces {
    /// Channel `asked.channel_id` as `principal` sees it, with who made it
    /// and who is in it.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see; `Invalid` for a malformed
    /// id; `Unavailable` when a module fails.
    pub async fn fetch_channel_details(
        &self,
        principal: Uuid,
        asked: &contract::FetchChannelDetails,
    ) -> Result<contract::ChannelDetails, Error> {
        let (c, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        let listing = self.listing(principal, &w).await?;
        let private = listing.is_private(c.id);
        let joins = channel_list(w.kind, w.channel_list.as_deref()) == ChannelList::Joined;
        let everyone = !private && (!joins || w.default_channel_id == Some(c.id));
        let limit = i64::try_from(DETAILS_MEMBERS_MAX).unwrap_or(i64::MAX);
        let made_by = [c.created_by];
        let (members, creator) = tokio::join!(
            async {
                if everyone {
                    Ok(Vec::new())
                } else if private {
                    self.access
                        .store()
                        .people_of(w.id, c.id, limit)
                        .await
                        .map_err(unavailable)
                } else {
                    self.conversation
                        .joined_members(c.id, limit)
                        .await
                        .map_err(unavailable)
                }
            },
            self.identity.store().profiles(&made_by),
        );
        let created_by_name = creator
            .map_err(unavailable)?
            .into_iter()
            .next()
            .map(|p| p.display_name)
            .unwrap_or_default();
        let can_manage = d.allows(ChannelPermission::Manage);
        let next_post_at_ms = self.next_post_at(principal, &c, d).await?;
        Ok(contract::ChannelDetails {
            channel: Some(listing.to_contract(c, d)),
            created_by_name,
            can_manage,
            everyone,
            member_ids: members?
                .into_iter()
                .map(|m| m.as_bytes().to_vec())
                .collect(),
            next_post_at_ms,
        })
    }
}

#[cfg(test)]
#[path = "channel_details_tests.rs"]
mod tests;
