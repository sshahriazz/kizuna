//! Mentions (slice 7.4; docs/02 §9.1, docs/03 §5.6): which of the
//! mentions a message's text asks for may ping, decided before it is
//! written.
//!
//! - **Asked:** the text's tokens (`kizuna_contract_messaging::mentions`),
//!   each once; more than `MENTIONS_MAX` people and roles is refused.
//! - **Kept:** a person who is an active member of the workspace; a role
//!   of the workspace that anyone may ping (mentionable, not the base
//!   role); any role, `@channel` and `@here` only with the channel's
//!   `mention_everyone` (managers, or posters with the capability). The
//!   rest is dropped, not refused, as in Discord: the message is sent and
//!   the token shows as plain text.
//! - **In a DM** (9.1, [`dm_mentions`]): its participants only, with no
//!   query.
//! - **Cost:** nothing for a message without mentions. Otherwise one
//!   query each for people and roles, run together, and one permission
//!   check through the decision cache, only when a broad mention or a
//!   role anyone can't ping needs it.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging as contract;
use kizuna_module_access::Question;
use kizuna_module_messaging::Mentions;
use uuid::Uuid;

use super::{Error, Workspaces, unavailable};

impl Workspaces {
    /// The mentions in `text` that `principal` may ping in `channel` of
    /// `workspace`, in the order first written.
    ///
    /// # Errors
    /// `Invalid` (`TOO_MANY_MENTIONS`); `Unavailable` when a module fails.
    pub(super) async fn kept_mentions(
        &self,
        principal: Uuid,
        (workspace, channel): (Uuid, Uuid),
        text: &str,
    ) -> Result<Mentions, Error> {
        let asked = contract::mentions(text).map_err(|why| Error::Invalid(why.into()))?;
        if asked.is_empty() {
            return Ok(Mentions::default());
        }
        let users: Vec<Uuid> = asked.users.iter().map(|b| Uuid::from_bytes(*b)).collect();
        let roles: Vec<Uuid> = asked.roles.iter().map(|b| Uuid::from_bytes(*b)).collect();
        let (members, found) = tokio::join!(
            self.directory.members_among(workspace, &users),
            self.access.store().mention_roles(workspace, &roles),
        );
        let members = members.map_err(unavailable)?;
        let found = found.map_err(unavailable)?;
        let needs_permission = asked.broad() || found.iter().any(|r| !r.free);
        let may_everyone = needs_permission
            && self
                .access
                .authorizer()
                .check(
                    principal,
                    Question::Channel {
                        workspace: Some(workspace),
                        channel: self.asked_of(channel),
                        permission: ChannelPermission::MentionEveryone,
                    },
                )
                .await;
        Ok(Mentions {
            users: users.into_iter().filter(|u| members.contains(u)).collect(),
            roles: roles
                .into_iter()
                .filter(|id| {
                    found
                        .iter()
                        .any(|r| r.id == *id && (r.free || may_everyone))
                })
                .collect(),
            everyone: asked.everyone && may_everyone,
            here: asked.here && may_everyone,
        })
    }
}

/// The mentions in `text` that may ping in a DM (9.1) among `people`:
/// its participants only; no roles, `@here` or `@channel`.
///
/// # Errors
/// `Invalid` (`TOO_MANY_MENTIONS`).
pub(super) fn dm_mentions(text: &str, people: &[Uuid]) -> Result<Mentions, Error> {
    let asked = contract::mentions(text).map_err(|why| Error::Invalid(why.into()))?;
    Ok(Mentions {
        users: asked
            .users
            .iter()
            .map(|b| Uuid::from_bytes(*b))
            .filter(|u| people.contains(u))
            .collect(),
        ..Mentions::default()
    })
}

/// Puts `m` on `out`, as the contract carries it.
pub(super) fn set(out: &mut contract::ChatMessage, m: &Mentions) {
    let ids = |v: &[Uuid]| v.iter().map(|u| u.as_bytes().to_vec()).collect();
    out.mention_user_ids = ids(&m.users);
    out.mention_role_ids = ids(&m.roles);
    out.mention_everyone = m.everyone;
    out.mention_here = m.here;
}

#[cfg(test)]
#[path = "mentions_tests.rs"]
mod mentions_tests;
