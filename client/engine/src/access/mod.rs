//! Access (C20): a workspace's roles and what each may do, the roles
//! members hold, channels' lists and mutes, bans, timeouts and automod,
//! what the person may do and why not, and rules screening. The intents
//! (each checked by the contract's rules first, as the server checks
//! them), and what the backend's events do to the access store
//! (`stores`).

mod stores;

use kizuna_client_core::backend::access::{check_held, check_order, reason};
use kizuna_client_core::backend::{
    AccessLevel, AutomodChange, ChannelId, Command, DeleteWindow, HeldRole, Moment, MuteFor,
    PersonId, Refusal, RoleChange, RoleDraft, RoleId, ScreeningChange, Subject, TimeoutFor,
    WorkspaceGrant, WorkspaceId,
};
use kizuna_client_store::Fetch;

use crate::requests::access as requests;
use crate::{Engine, Outcome};

/// What the person (or the app) wants of access (C20). Fetches are kept by
/// the access store and fetched again on every signed-in connection not
/// resumed; a change's answer (and its event, on the person's other
/// devices) changes what is loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessIntent {
    // ── Roles (10.1) ────────────────────────────────────────────────────
    /// `workspace`'s roles, grants and where the person stands.
    FetchRoles { workspace: WorkspaceId },
    /// Make a role (its name and colour checked).
    CreateRole { draft: RoleDraft },
    /// Change a role (what is set, checked).
    UpdateRole { change: RoleChange },
    /// Every role but the base, most senior first (each once).
    ReorderRoles {
        workspace: WorkspaceId,
        order: Vec<RoleId>,
    },
    /// Delete a role.
    DeleteRole { role: RoleId },
    /// The roles `person` holds besides the base, whole (at most the
    /// contract's, each once).
    SetMemberRoles {
        workspace: WorkspaceId,
        person: PersonId,
        roles: Vec<HeldRole>,
    },
    /// Allow a role or a person something (a capability the contract
    /// knows).
    Grant { grant: WorkspaceGrant },
    /// Take it back.
    Revoke {
        workspace: WorkspaceId,
        capability: String,
        from: Subject,
    },

    // ── Channels (5.2, 10.2) ────────────────────────────────────────────
    /// Put a role or a person on `channel`'s list at `level`, for good or
    /// until a time.
    SetChannelAccess {
        channel: ChannelId,
        to: Subject,
        level: AccessLevel,
        until_ms: Option<i64>,
    },
    /// Add `person` to `channel` at `level` ("Add people"): someone on its
    /// list already keeps their level.
    AddToChannel {
        channel: ChannelId,
        person: PersonId,
        level: AccessLevel,
    },
    /// Take a role or a person off `channel`'s list.
    RemoveChannelAccess { channel: ChannelId, from: Subject },
    /// `channel`'s list and mutes (of `workspace`).
    FetchChannelAccess {
        workspace: WorkspaceId,
        channel: ChannelId,
    },
    /// Mute `person` in `channel` (the reason checked).
    MuteMember {
        channel: ChannelId,
        person: PersonId,
        duration: MuteFor,
        reason: String,
    },
    /// End a mute.
    UnmuteMember {
        channel: ChannelId,
        person: PersonId,
    },

    // ── Moderation (10.4, 10.5) ─────────────────────────────────────────
    /// Ban `person` (the reason checked).
    BanMember {
        workspace: WorkspaceId,
        person: PersonId,
        reason: String,
        delete_messages: DeleteWindow,
    },
    /// Lift a ban.
    UnbanMember {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// Time `person` out (the reason checked).
    TimeoutMember {
        workspace: WorkspaceId,
        person: PersonId,
        duration: TimeoutFor,
        reason: String,
    },
    /// End a timeout.
    EndTimeout {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// The newest bans and the timeouts in force.
    FetchBans { workspace: WorkspaceId },
    /// The next page of bans; unchanged if there is no more.
    FetchMoreBans { workspace: WorkspaceId },
    /// Automod's rules.
    FetchAutomodRules { workspace: WorkspaceId },
    /// Change them (what is set, checked).
    UpdateAutomod { change: AutomodChange },

    // ── Permissions and screening (10.3, 10.6) ──────────────────────────
    /// What the person may do in `workspace` and why not; fetched again
    /// whenever the server says it may have changed.
    FetchPermissions { workspace: WorkspaceId },
    /// Rules screening as the person sees it.
    FetchRulesScreening { workspace: WorkspaceId },
    /// Change it.
    UpdateRulesScreening { change: ScreeningChange },
    /// Agree to `workspace`'s rules.
    AgreeToRules { workspace: WorkspaceId },
}

/// Checked here: `command` goes, or the contract's words for what broke.
fn checked(check: Result<(), &'static str>, command: Command) -> Result<Command, Outcome> {
    check
        .map(|()| command)
        .map_err(|why| Outcome::Refused(Refusal::Invalid(why.to_owned())))
}

/// `raw` as a reason the contract takes.
fn reason_ok(raw: &str) -> Result<(), &'static str> {
    reason(raw).map(|_| ())
}

impl Engine {
    /// [`crate::Intent::Access`].
    pub(crate) fn access_intent(&mut self, intent: AccessIntent, now: Moment) -> Outcome {
        use AccessIntent as I;
        let command = match intent {
            I::FetchRoles { workspace } => return self.fetch_access(Fetch::Roles(workspace), now),
            I::CreateRole { draft } => checked(draft.check(), requests::create_role(draft)),
            I::UpdateRole { change } => checked(change.check(), requests::update_role(change)),
            I::ReorderRoles { workspace, order } => checked(
                check_order(&order),
                requests::reorder_roles(workspace, order),
            ),
            I::DeleteRole { role } => Ok(requests::delete_role(role)),
            I::SetMemberRoles {
                workspace,
                person,
                roles,
            } => checked(
                check_held(&roles),
                requests::set_member_roles(workspace, person, roles),
            ),
            I::Grant { grant } => checked(grant.check(), requests::grant(grant)),
            I::Revoke {
                workspace,
                capability,
                from,
            } => Ok(requests::revoke(workspace, capability, from)),
            I::SetChannelAccess {
                channel,
                to,
                level,
                until_ms,
            } => Ok(requests::set_channel_access(channel, to, level, until_ms)),
            I::AddToChannel {
                channel,
                person,
                level,
            } => Ok(requests::add_to_channel(channel, person, level)),
            I::RemoveChannelAccess { channel, from } => {
                Ok(requests::remove_channel_access(channel, from))
            }
            I::FetchChannelAccess { workspace, channel } => {
                let fetch = Fetch::ChannelAccess { workspace, channel };
                return self.fetch_access(fetch, now);
            }
            I::MuteMember {
                channel,
                person,
                duration,
                reason,
            } => checked(
                reason_ok(&reason),
                requests::mute_member(channel, person, duration, reason),
            ),
            I::UnmuteMember { channel, person } => Ok(requests::unmute_member(channel, person)),
            I::BanMember {
                workspace,
                person,
                reason,
                delete_messages,
            } => checked(
                reason_ok(&reason),
                requests::ban_member(workspace, person, reason, delete_messages),
            ),
            I::UnbanMember { workspace, person } => Ok(requests::unban_member(workspace, person)),
            I::TimeoutMember {
                workspace,
                person,
                duration,
                reason,
            } => checked(
                reason_ok(&reason),
                requests::timeout_member(workspace, person, duration, reason),
            ),
            I::EndTimeout { workspace, person } => Ok(requests::end_timeout(workspace, person)),
            I::FetchBans { workspace } => return self.fetch_access(Fetch::Bans(workspace), now),
            I::FetchMoreBans { workspace } => {
                return self.fetch_access(Fetch::MoreBans(workspace), now);
            }
            I::FetchAutomodRules { workspace } => {
                return self.fetch_access(Fetch::Automod(workspace), now);
            }
            I::UpdateAutomod { change } => {
                checked(change.check(), requests::update_automod(change))
            }
            I::FetchPermissions { workspace } => {
                return self.fetch_access(Fetch::Permissions(workspace), now);
            }
            I::FetchRulesScreening { workspace } => {
                return self.fetch_access(Fetch::Screening(workspace), now);
            }
            I::UpdateRulesScreening { change } => Ok(requests::update_rules_screening(change)),
            I::AgreeToRules { workspace } => Ok(requests::agree_to_rules(workspace)),
        };
        match command {
            Ok(command) => self.ask(command, now),
            Err(refused) => refused,
        }
    }
}
