//! Effective permissions (slice 10.3; docs/03 §5.3):
//! `access.fetch_effective_permissions` gives what the caller may do in a
//! workspace and in each channel of it they can see, from the decision
//! cache (SpiceDB's answers, revocations applied at once), and why not
//! where they can't, so the apps hide or disable controls and say why.
//! The apps never work permissions out themselves.
//!
//! - One decision for the workspace and one per channel (the cache's,
//!   as the sidebar's), the caller's position, and their timeout and
//!   mutes in force (two reads on indexes).
//! - Why not: timed out (everything but seeing and reading), muted in the
//!   channel (posting, reacting, pinning, @everyone), not agreed to the
//!   rules yet (the same as a mute, everywhere; 10.6), or not granted.
//! - [`Affected`] is who a change may have changed things for; the gateway
//!   tells them with `access.permissions_changed` once SpiceDB has it.

use kizuna_contract_access::permissions::{self as p, Because};
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_module_access::Resource;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// Whose permissions in `workspace` a change may have changed (told with
/// `access.permissions_changed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affected {
    pub workspace: Uuid,
    pub people: Vec<Uuid>,
}

impl Affected {
    /// One person.
    #[must_use]
    pub fn one(workspace: Uuid, person: Uuid) -> Self {
        Self {
            workspace,
            people: vec![person],
        }
    }
}

/// What mutes take in a channel (and waiting to agree to the rules, in
/// every channel).
const MUTED: [ChannelPermission; 4] = [
    ChannelPermission::Post,
    ChannelPermission::React,
    ChannelPermission::Pin,
    ChannelPermission::MentionEveryone,
];

fn denied(name: &str, because: Because, until_ms: Option<i64>) -> p::Denied {
    p::Denied {
        name: name.to_owned(),
        because: because.into(),
        until_ms: until_ms.unwrap_or(0),
    }
}

/// Why `permission` isn't allowed in a channel, given the caller's timeout,
/// whether they still have to agree to the rules, and their mute there.
fn why_not(
    permission: ChannelPermission,
    (timed_out, awaiting): (Option<i64>, bool),
    muted: Option<i64>,
) -> (Because, Option<i64>) {
    if permission != ChannelPermission::View && timed_out.is_some() {
        return (Because::TimedOut, timed_out);
    }
    if awaiting && MUTED.contains(&permission) {
        return (Because::RulesNotAgreed, None);
    }
    if muted.is_some() && MUTED.contains(&permission) {
        return (Because::Muted, muted);
    }
    (Because::NotGranted, None)
}

impl Workspaces {
    /// What `principal` may do in the asked workspace and its channels.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` for someone who isn't a
    /// member; `Unavailable` when a module fails.
    pub async fn effective_permissions(
        &self,
        principal: Uuid,
        asked: &p::FetchEffectivePermissions,
    ) -> Result<p::EffectivePermissions, Error> {
        let ws =
            Uuid::from_slice(&asked.workspace_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let standing = self.standing(principal, ws).await?;
        let a = self.access.authorizer();
        let store = self.access.store();
        let (d, channels, sanctions, agreement) = tokio::join!(
            a.decide(principal, Resource::Workspace(ws)),
            self.seen_channels(principal, ws),
            store.sanctions(ws, principal),
            store.agreement(ws, principal),
        );
        let channels = channels?;
        let (timed_out, mutes) = sanctions.map_err(unavailable)?;
        let timed_out = timed_out.filter(|_| !standing.owner);
        let awaiting =
            !standing.owner && agreement.map_err(unavailable)?.is_some_and(|a| a.waiting());
        let cap_because = if timed_out.is_some() {
            (Because::TimedOut, timed_out)
        } else {
            (Because::NotGranted, None)
        };
        Ok(p::EffectivePermissions {
            workspace_id: asked.workspace_id.clone(),
            owner: standing.owner,
            my_position: standing.position,
            capabilities: d
                .capabilities()
                .into_iter()
                .map(|c| c.name().to_owned())
                .collect(),
            denied: Capability::ALL
                .into_iter()
                .filter(|c| !d.can(*c))
                .map(|c| denied(c.name(), cap_because.0, cap_because.1))
                .collect(),
            channels: channels
                .into_iter()
                .map(|(c, d)| {
                    let muted = mutes.get(&c.id).copied();
                    p::ChannelPermissions {
                        channel_id: c.id.as_bytes().to_vec(),
                        allowed: d
                            .permissions()
                            .into_iter()
                            .map(|x| x.name().to_owned())
                            .collect(),
                        denied: ChannelPermission::ALL
                            .into_iter()
                            .filter(|x| !d.allows(*x))
                            .map(|x| {
                                let (because, until) = why_not(x, (timed_out, awaiting), muted);
                                denied(x.name(), because, until)
                            })
                            .collect(),
                    }
                })
                .collect(),
        })
    }

    /// Everyone in `workspace`, for a change that may touch anyone there
    /// (a role's grants, access or place).
    ///
    /// # Errors
    /// `Unavailable` when directory fails.
    pub(super) async fn everyone_in(&self, workspace: Uuid) -> Result<Affected, Error> {
        Ok(Affected {
            workspace,
            people: self
                .directory
                .members(workspace)
                .await
                .map_err(unavailable)?,
        })
    }
}

#[cfg(test)]
#[path = "permission_fuzz_tests.rs"]
mod fuzz;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_not_says_the_strongest_reason() {
        let (t, m) = (Some(1_000), Some(2_000));
        assert_eq!(
            why_not(ChannelPermission::Post, (t, true), m),
            (Because::TimedOut, t)
        );
        assert_eq!(
            why_not(ChannelPermission::Post, (None, true), m),
            (Because::RulesNotAgreed, None)
        );
        assert_eq!(
            why_not(ChannelPermission::Post, (None, false), m),
            (Because::Muted, m)
        );
        assert_eq!(
            why_not(ChannelPermission::Manage, (None, true), m),
            (Because::NotGranted, None)
        );
        assert_eq!(
            why_not(ChannelPermission::View, (t, false), None),
            (Because::NotGranted, None)
        );
    }
}
