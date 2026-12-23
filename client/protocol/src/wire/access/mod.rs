//! Access on the wire (C20): roles and grants (slice 10.1: `roles`), a
//! channel's access and mutes (5.2, 10.2: `channels`), bans, timeouts and
//! automod (10.4, 10.5: `moderation`), effective permissions and rules
//! screening (10.3, 10.6: `screening`). This file routes each command,
//! answer and push to its file.

mod channels;
mod moderation;
mod roles;
mod screening;

use kizuna_client_core::backend::{AccessCommand, AccessPush, AccessReply, IdError, Push, Subject};
use kizuna_contract_access::{self as access, channel_access, moderation as sanctions};
use kizuna_contract_access::{permissions, roles as editor, screening as rules};
use kizuna_contract_envelope::{Any, Message};

use super::Fault;
use super::Request;
use super::ids::{id, optional_id};

pub(super) fn request(command: &AccessCommand) -> Request {
    use AccessCommand as C;
    match command {
        C::FetchRoles { workspace } => roles::fetch(*workspace),
        C::CreateRole(draft) => roles::create(draft),
        C::UpdateRole(change) => roles::update(change),
        C::ReorderRoles { workspace, order } => roles::reorder(*workspace, order),
        C::DeleteRole { role } => roles::delete(*role),
        C::SetMemberRoles {
            workspace,
            person,
            roles: held,
        } => roles::set_held(*workspace, *person, held),
        C::Grant(grant) => roles::grant(grant),
        C::Revoke {
            workspace,
            capability,
            from,
        } => roles::revoke(*workspace, capability, *from),
        C::SetChannelAccess {
            channel,
            to,
            level,
            until_ms,
        } => channels::set(*channel, *to, *level, *until_ms, false),
        C::AddToChannel {
            channel,
            person,
            level,
        } => channels::set(*channel, Subject::Person(*person), *level, None, true),
        C::RemoveChannelAccess { channel, from } => channels::remove(*channel, *from),
        C::FetchChannelAccess { channel } => channels::fetch(*channel),
        C::MuteMember {
            channel,
            person,
            duration,
            reason,
        } => channels::mute(*channel, *person, *duration, reason),
        C::UnmuteMember { channel, person } => channels::unmute(*channel, *person),
        C::BanMember {
            workspace,
            person,
            reason,
            delete_messages,
        } => moderation::ban(*workspace, *person, reason, *delete_messages),
        C::UnbanMember { workspace, person } => moderation::unban(*workspace, *person),
        C::TimeoutMember {
            workspace,
            person,
            duration,
            reason,
        } => moderation::time_out(*workspace, *person, *duration, reason),
        C::EndTimeout { workspace, person } => moderation::end_timeout(*workspace, *person),
        C::FetchBans(query) => moderation::fetch_bans(query),
        C::FetchAutomodRules { workspace } => moderation::fetch_automod(*workspace),
        C::UpdateAutomod(change) => moderation::update_automod(change),
        C::FetchEffectivePermissions { workspace } => screening::fetch_permissions(*workspace),
        C::FetchRulesScreening { workspace } => screening::fetch(*workspace),
        C::UpdateRulesScreening(change) => screening::update(change),
        C::AgreeToRules { workspace } => screening::agree(*workspace),
    }
}

pub(super) fn reply(command: &AccessCommand, any: &Any) -> Result<AccessReply, Fault> {
    use AccessCommand as C;
    Ok(match command {
        C::FetchRoles { workspace } | C::ReorderRoles { workspace, .. } => {
            AccessReply::Roles(roles::roles(*workspace, any)?)
        }
        C::CreateRole(_) | C::UpdateRole(_) => AccessReply::Role(roles::one(any)?),
        C::DeleteRole { .. } => AccessReply::RoleDeleted(roles::deleted(any)?),
        C::SetMemberRoles { .. } => AccessReply::MemberRoles(roles::held_by(any)?),
        C::Grant(_) => AccessReply::Granted(roles::granted(any)?),
        C::Revoke { .. } => AccessReply::Revoked(roles::granted(any)?),
        C::SetChannelAccess { .. } | C::AddToChannel { .. } | C::RemoveChannelAccess { .. } => {
            AccessReply::ChannelAccessChanged(channels::changed(any)?)
        }
        C::FetchChannelAccess { .. } => AccessReply::ChannelAccess(channels::list(any)?),
        C::MuteMember { .. } | C::UnmuteMember { .. } => AccessReply::Mute(channels::muted(any)?),
        C::BanMember { .. } | C::UnbanMember { .. } => AccessReply::Ban(moderation::banned(any)?),
        C::TimeoutMember { .. } | C::EndTimeout { .. } => {
            AccessReply::Timeout(moderation::timed_out(any)?)
        }
        C::FetchBans(query) => AccessReply::Bans(moderation::bans(query.workspace, any)?),
        C::FetchAutomodRules { .. } | C::UpdateAutomod(_) => {
            AccessReply::Automod(moderation::automod(any)?)
        }
        C::FetchEffectivePermissions { .. } => {
            AccessReply::Permissions(screening::permissions(any)?)
        }
        C::FetchRulesScreening { .. } | C::UpdateRulesScreening(_) | C::AgreeToRules { .. } => {
            AccessReply::Screening(screening::screening(any)?)
        }
    })
}

/// An access event this build knows: `None` for one it doesn't, or that
/// doesn't decode.
pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    use AccessPush as P;
    let pushed = match kind {
        editor::ROLE_CREATED => event(payload, roles::role)?.map(P::RoleCreated),
        editor::ROLE_UPDATED => event(payload, roles::role)?.map(P::RoleUpdated),
        editor::ROLE_DELETED => event(payload, roles::role_deleted)?.map(P::RoleDeleted),
        editor::ROLE_ASSIGNED => event(payload, roles::member_roles)?.map(P::RoleAssigned),
        editor::ROLE_UNASSIGNED => event(payload, roles::member_roles)?.map(P::RoleUnassigned),
        editor::GRANT_SET => event(payload, roles::grant_of)?.map(P::GrantSet),
        editor::GRANT_REMOVED => event(payload, roles::grant_of)?.map(P::GrantRemoved),
        access::CHANNEL_ACCESS_SET => event(payload, channels::change)?.map(P::ChannelAccessSet),
        access::CHANNEL_ACCESS_REMOVED => {
            event(payload, channels::change)?.map(P::ChannelAccessRemoved)
        }
        channel_access::MEMBER_MUTED => event(payload, channels::mute_of)?.map(P::MemberMuted),
        channel_access::MEMBER_UNMUTED => event(payload, channels::mute_of)?.map(P::MemberUnmuted),
        sanctions::MEMBER_BANNED => event(payload, moderation::ban_of)?.map(P::MemberBanned),
        sanctions::MEMBER_UNBANNED => event(payload, moderation::ban_of)?.map(P::MemberUnbanned),
        sanctions::MEMBER_TIMED_OUT => {
            event(payload, moderation::timeout_of)?.map(P::MemberTimedOut)
        }
        sanctions::TIMEOUT_ENDED => event(payload, moderation::timeout_of)?.map(P::TimeoutEnded),
        sanctions::AUTOMOD_UPDATED => {
            event(payload, moderation::automod_of)?.map(P::AutomodUpdated)
        }
        rules::RULES_SCREENING_UPDATED => {
            event(payload, screening::screening_of)?.map(P::RulesScreeningUpdated)
        }
        permissions::PERMISSIONS_CHANGED => {
            event(payload, |c: permissions::PermissionsChanged| {
                id(&c.workspace_id).map(|workspace| P::PermissionsChanged { workspace })
            })?
        }
        _ => None,
    };
    Ok(pushed.map(Push::Access))
}

/// An event's payload as message `M`, read by `read` (`None`: it doesn't
/// decode).
fn event<M: Message + Default, T>(
    payload: &[u8],
    read: impl FnOnce(M) -> Result<T, IdError>,
) -> Result<Option<T>, IdError> {
    M::decode(payload).ok().map(read).transpose()
}

/// Whom a grant or an access line names: the wire's role and person
/// (`(role_id, principal_id)`), one of them empty.
fn who(subject: Subject) -> (Vec<u8>, Vec<u8>) {
    (optional_id(subject.role()), optional_id(subject.person()))
}

/// The role, or else the person, the wire names (neither: a bad id).
fn subject(role: &[u8], person: &[u8]) -> Result<Subject, IdError> {
    if role.is_empty() {
        id(person).map(Subject::Person)
    } else {
        id(role).map(Subject::Role)
    }
}
