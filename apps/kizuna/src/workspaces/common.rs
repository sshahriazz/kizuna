//! Channels in common (slice 3.4, `conversation.fetch_common_channels`):
//! "Channels with Mei and you" on a full profile.
//!
//! The channels of the workspace the asker can see, kept where the other
//! person's check says they can see them too (the decision cache, one
//! lookup each; fail closed). Only the asker's channels can come back, so
//! nothing they couldn't see is shown. Someone who isn't a member has none
//! in common; asked about yourself, your channels. Until 5.2 every channel
//! is public, so the two lists are the same.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation as conv;
use kizuna_module_access::Resource;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// The channels of `asked`'s workspace both `principal` and the person
    /// asked about can see, in the sidebar's order.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_A_MEMBER`) when
    /// `principal` isn't a member; `Unavailable` when a module fails.
    pub async fn fetch_common_channels(
        &self,
        principal: Uuid,
        asked: &conv::FetchCommonChannels,
    ) -> Result<conv::CommonChannels, Error> {
        let other =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let workspace =
            Uuid::from_slice(&asked.workspace_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        self.directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(conv::NOT_A_MEMBER))?;
        let mine = self.seen_channels(principal, workspace).await?;
        if other == principal {
            return Ok(conv::CommonChannels {
                channel_ids: mine.iter().map(|(c, _)| c.id.as_bytes().to_vec()).collect(),
            });
        }
        let member = self
            .directory
            .membership(workspace, other)
            .await
            .map_err(unavailable)?
            .is_some();
        if !member {
            return Ok(conv::CommonChannels::default());
        }
        let a = self.access.authorizer();
        let theirs = futures_util::future::join_all(mine.iter().map(|(c, _)| {
            a.decide(
                other,
                Resource::Channel {
                    workspace: Some(workspace),
                    channel: c.id,
                },
            )
        }))
        .await;
        Ok(conv::CommonChannels {
            channel_ids: mine
                .iter()
                .zip(theirs)
                .filter(|(_, d)| d.allows(ChannelPermission::View))
                .map(|((c, _), _)| c.id.as_bytes().to_vec())
                .collect(),
        })
    }
}

#[cfg(test)]
#[path = "common_tests.rs"]
mod tests;
