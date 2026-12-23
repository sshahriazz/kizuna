//! The session's commands (split from [`super::session`]): each command
//! type's handler, the dispatch from `Command.type`, and the replies. A
//! session runs them one at a time ([`execute`]), rate-limited first.
//!
//! Every handler decodes its payload, asks the module that owns the answer
//! (identity, the workspace service), and turns the result or the refusal
//! into a reply; details of failures go to the log, never to the client.

use std::sync::Arc;

use kizuna_contract_conversation as conversation;
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Any, Command, Error, ErrorCode, Reply};
use kizuna_contract_identity::profiles;
use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_contract_messaging as messaging;
use kizuna_module_identity::{Identity, RevokeTarget};

use crate::workspaces::{self, Workspaces};

use super::channels;
use super::metrics;

#[path = "commands_audit.rs"]
mod audit;
#[path = "commands_channel_access.rs"]
mod channel_access;
#[path = "commands_channel_settings.rs"]
mod channel_settings;
#[path = "commands_compliance.rs"]
mod compliance;
#[path = "commands_discover.rs"]
mod discover;
#[path = "commands_dms.rs"]
mod dms;
#[path = "commands_drafts.rs"]
mod drafts;
#[path = "commands_edits.rs"]
mod edits;
#[path = "commands_media.rs"]
mod files;
#[path = "commands_forums.rs"]
mod forums;
#[path = "commands_group_dms.rs"]
mod group_dms;
#[path = "commands_invitees.rs"]
mod invitees;
#[path = "commands_joining.rs"]
mod joining;
#[path = "commands_moderation.rs"]
mod moderation;
#[path = "commands_overview.rs"]
mod overview;
#[path = "commands_people.rs"]
mod people;
#[path = "commands_permissions.rs"]
mod permissions;
#[path = "commands_pins.rs"]
mod pins;
#[path = "commands_prefs.rs"]
mod prefs;
#[path = "commands_presence.rs"]
mod presence;
#[path = "commands_profiles.rs"]
mod profile;
#[path = "commands_reactions.rs"]
mod reactions;
#[path = "commands_readstate.rs"]
mod read;
#[path = "commands_roles.rs"]
mod roles;
#[path = "commands_screening.rs"]
mod screening;
#[path = "commands_switcher.rs"]
mod switcher;
#[path = "commands_threads.rs"]
mod threads;
#[path = "commands_typing.rs"]
mod typing;

use super::registry::{Caller, Sessions};
use kizuna_contract_readstate as readstate;

/// The `Any` type of an empty answer (`gateway.ping`).
pub const EMPTY_TYPE_URL: &str = "type.googleapis.com/google.protobuf.Empty";
/// The longest command type kept for logs.
const MAX_TYPE_LEN: usize = 64;

/// What commands run with: who is signed in, and the modules.
pub struct Commands {
    /// `None`: a signed-out app (ping only).
    pub caller: Option<Caller>,
    pub identity: Identity,
    pub sessions: Sessions,
    /// Everyone's presence here (slice 8.1).
    pub presence: super::presence::Presence,
    pub workspaces: Workspaces,
    /// This connection (its place in [`Sessions`]): what it subscribes to.
    pub connection: uuid::Uuid,
    /// Where the connection comes from (joins are limited by it, 4.8).
    pub ip: std::net::IpAddr,
    /// Joins from Discover, per account and per address (slice 4.8).
    pub joins: Arc<super::joins::JoinLimits>,
}

impl Commands {
    /// What delivery needs.
    fn here(&self) -> channels::Here<'_> {
        channels::Here {
            sessions: &self.sessions,
            workspaces: &self.workspaces,
            presence: &self.presence,
        }
    }
}

/// Runs an admitted command under the kernel's handler wrapper.
pub(super) async fn execute(command: Command, commands: &Commands) -> Reply {
    let req_id = command.req_id;
    let handler = handler_name(&command.r#type);
    let ran = kizuna_kernel::handler::run(handler, dispatch(&command, commands)).await;
    match ran {
        Ok(result) => Reply {
            req_id,
            result: Some(result),
        },
        Err(panicked) => {
            let reply = error(req_id, ErrorCode::Internal, "Something went wrong", 0);
            if let Some(reply::Result::Error(e)) = &reply.result {
                tracing::error!(error = %panicked, handler, error_id = %e.error_id, "command panicked");
            }
            reply
        }
    }
}

/// The command's handler name (a metric attribute: known names only).
fn handler_name(command_type: &str) -> &'static str {
    match command_type {
        "gateway.ping" => "ws.gateway.ping",
        sessions::FETCH_SESSIONS => "ws.identity.fetch_sessions",
        sessions::REVOKE_SESSION => "ws.identity.revoke_session",
        directory::FETCH_MY_WORKSPACES => "ws.directory.fetch_my_workspaces",
        directory::CREATE_WORKSPACE => "ws.directory.create_workspace",
        directory::CREATE_INVITE => "ws.directory.create_invite",
        directory::FETCH_INVITES => "ws.directory.fetch_invites",
        directory::REVOKE_INVITE => "ws.directory.revoke_invite",
        directory::ACCEPT_INVITE => "ws.directory.accept_invite",
        directory::INVITE_MEMBERS => "ws.directory.invite_members",
        directory::FETCH_MY_INVITES => "ws.directory.fetch_my_invites",
        directory::DECLINE_INVITE => "ws.directory.decline_invite",
        kizuna_contract_identity::people::SEARCH_PEOPLE => "ws.identity.search_people",
        directory::FETCH_MEMBERS => "ws.directory.fetch_members",
        directory::REORDER_WORKSPACES => "ws.directory.reorder_workspaces",
        directory::LEAVE_WORKSPACE => "ws.directory.leave_workspace",
        directory::KICK_MEMBER => "ws.directory.kick_member",
        directory::UPDATE_WORKSPACE => "ws.directory.update_workspace",
        directory::TRANSFER_OWNERSHIP => "ws.directory.transfer_ownership",
        kizuna_contract_messaging::stats::FETCH_WORKSPACE_STATS => {
            "ws.messaging.fetch_workspace_stats"
        }
        kizuna_contract_access::FETCH_ROLES => "ws.access.fetch_roles",
        kizuna_contract_access::SET_CHANNEL_ACCESS => "ws.access.set_channel_access",
        kizuna_contract_access::REMOVE_CHANNEL_ACCESS => "ws.access.remove_channel_access",
        kizuna_contract_access::channel_access::FETCH_CHANNEL_ACCESS => {
            "ws.access.fetch_channel_access"
        }
        kizuna_contract_access::channel_access::MUTE_MEMBER => "ws.access.mute_member",
        kizuna_contract_access::permissions::FETCH_EFFECTIVE_PERMISSIONS => {
            "ws.access.fetch_effective_permissions"
        }
        kizuna_contract_access::channel_access::UNMUTE_MEMBER => "ws.access.unmute_member",
        kizuna_contract_access::roles::CREATE_ROLE => "ws.access.create_role",
        kizuna_contract_access::roles::UPDATE_ROLE => "ws.access.update_role",
        kizuna_contract_access::roles::REORDER_ROLES => "ws.access.reorder_roles",
        kizuna_contract_access::roles::DELETE_ROLE => "ws.access.delete_role",
        kizuna_contract_access::roles::SET_MEMBER_ROLES => "ws.access.set_member_roles",
        kizuna_contract_access::roles::GRANT => "ws.access.grant",
        kizuna_contract_access::roles::REVOKE => "ws.access.revoke",
        kizuna_contract_access::moderation::BAN_MEMBER => "ws.access.ban_member",
        kizuna_contract_access::moderation::UNBAN_MEMBER => "ws.access.unban_member",
        kizuna_contract_access::moderation::TIMEOUT_MEMBER => "ws.access.timeout_member",
        kizuna_contract_access::moderation::END_TIMEOUT => "ws.access.end_timeout",
        kizuna_contract_access::moderation::FETCH_BANS => "ws.access.fetch_bans",
        kizuna_contract_access::moderation::FETCH_AUTOMOD_RULES => "ws.access.fetch_automod_rules",
        kizuna_contract_access::moderation::UPDATE_AUTOMOD => "ws.access.update_automod",
        kizuna_contract_access::screening::FETCH_RULES_SCREENING => {
            "ws.access.fetch_rules_screening"
        }
        kizuna_contract_access::screening::UPDATE_RULES_SCREENING => {
            "ws.access.update_rules_screening"
        }
        kizuna_contract_access::screening::AGREE_TO_RULES => "ws.access.agree_to_rules",
        directory::discover::DISCOVER_WORKSPACES => "ws.directory.discover_workspaces",
        directory::discover::PREVIEW_WORKSPACE => "ws.directory.preview_workspace",
        directory::discover::JOIN_WORKSPACE => "ws.directory.join_workspace",
        directory::discover::SET_DISCOVER_HIDDEN => "ws.directory.set_discover_hidden",
        directory::discover::FETCH_DISCOVER_HIDDEN => "ws.directory.fetch_discover_hidden",
        kizuna_contract_compliance::REQUEST_DATA_EXPORT => "ws.compliance.request_data_export",
        kizuna_contract_compliance::FETCH_DATA_REQUESTS => "ws.compliance.fetch_data_requests",
        kizuna_contract_compliance::REQUEST_ACCOUNT_ERASURE => {
            "ws.compliance.request_account_erasure"
        }
        kizuna_contract_compliance::CANCEL_ACCOUNT_ERASURE => {
            "ws.compliance.cancel_account_erasure"
        }
        messaging::held::FETCH_HELD_MESSAGES => "ws.messaging.fetch_held_messages",
        messaging::held::REVIEW_HELD_MESSAGE => "ws.messaging.review_held_message",
        readstate::MARK_READ => "ws.readstate.mark_read",
        readstate::FETCH_READ_STATES => "ws.readstate.fetch_read_states",
        readstate::SET_NOTIFICATION_PREFS => "ws.readstate.set_notification_prefs",
        readstate::FETCH_NOTIFICATION_PREFS => "ws.readstate.fetch_notification_prefs",
        readstate::FETCH_NOTIFICATIONS => "ws.readstate.fetch_notifications",
        readstate::SET_NOTIFICATIONS_READ => "ws.readstate.set_notifications_read",
        conversation::FETCH_CHANNELS => "ws.conversation.fetch_channels",
        conversation::FETCH_COMMON_CHANNELS => "ws.conversation.fetch_common_channels",
        conversation::CREATE_CHANNEL => "ws.conversation.create_channel",
        conversation::CREATE_CATEGORY => "ws.conversation.create_category",
        conversation::joining::BROWSE_CHANNELS => "ws.conversation.browse_channels",
        conversation::joining::JOIN_CHANNEL => "ws.conversation.join_channel",
        conversation::joining::LEAVE_CHANNEL => "ws.conversation.leave_channel",
        conversation::joining::HIDE_CHANNEL => "ws.conversation.hide_channel",
        conversation::settings::UPDATE_CHANNEL => "ws.conversation.update_channel",
        conversation::details::FETCH_CHANNEL_DETAILS => "ws.conversation.fetch_channel_details",
        conversation::settings::ARCHIVE_CHANNEL => "ws.conversation.archive_channel",
        conversation::OPEN_DM => "ws.conversation.open_dm",
        conversation::FETCH_DMS => "ws.conversation.fetch_dms",
        conversation::group_dms::ADD_TO_GROUP_DM => "ws.conversation.add_to_group_dm",
        conversation::group_dms::RENAME_GROUP_DM => "ws.conversation.rename_group_dm",
        conversation::group_dms::LEAVE_GROUP_DM => "ws.conversation.leave_group_dm",
        conversation::threads::CREATE_THREAD => "ws.conversation.create_thread",
        conversation::threads::SET_THREAD_FOLLOWING => "ws.conversation.set_thread_following",
        conversation::threads::FETCH_FOLLOWED_THREADS => "ws.conversation.fetch_followed_threads",
        conversation::forums::FETCH_FORUM_POSTS => "ws.conversation.fetch_forum_posts",
        conversation::search::SEARCH_CHANNELS => "ws.conversation.search_channels",
        conversation::forums::SET_FORUM_TAGS => "ws.conversation.set_forum_tags",
        conversation::forums::UPDATE_FORUM_POST => "ws.conversation.update_forum_post",
        messaging::SUBSCRIBE_CHANNELS => "ws.messaging.subscribe_channels",
        messaging::search::SEARCH_MESSAGES => "ws.messaging.search_messages",
        messaging::SEND_MESSAGE => "ws.messaging.send_message",
        messaging::FETCH_HISTORY => "ws.messaging.fetch_history",
        messaging::FETCH_CHANNEL_DELTAS => "ws.messaging.fetch_channel_deltas",
        messaging::reactions::ADD_REACTION => "ws.messaging.add_reaction",
        messaging::typing::START_TYPING => "ws.messaging.start_typing",
        messaging::reactions::REMOVE_REACTION => "ws.messaging.remove_reaction",
        messaging::reactions::FETCH_REACTIONS => "ws.messaging.fetch_reactions",
        messaging::edits::EDIT_MESSAGE => "ws.messaging.edit_message",
        messaging::edits::DELETE_MESSAGE => "ws.messaging.delete_message",
        messaging::edits::FETCH_REVISIONS => "ws.messaging.fetch_revisions",
        messaging::pins::PIN_MESSAGE => "ws.messaging.pin_message",
        messaging::pins::UNPIN_MESSAGE => "ws.messaging.unpin_message",
        messaging::pins::FETCH_PINS => "ws.messaging.fetch_pins",
        messaging::saved::SET_SAVED => "ws.messaging.set_saved",
        messaging::saved::FETCH_SAVED => "ws.messaging.fetch_saved",
        messaging::scheduled::SCHEDULE_MESSAGE => "ws.messaging.schedule_message",
        messaging::scheduled::RESCHEDULE_MESSAGE => "ws.messaging.reschedule_message",
        messaging::scheduled::CANCEL_SCHEDULED_MESSAGE => "ws.messaging.cancel_scheduled_message",
        messaging::scheduled::FETCH_SCHEDULED => "ws.messaging.fetch_scheduled",
        messaging::drafts::UPDATE_DRAFT => "ws.messaging.update_draft",
        messaging::drafts::FETCH_DRAFTS => "ws.messaging.fetch_drafts",
        messaging::drafts::FETCH_DRAFT => "ws.messaging.fetch_draft",
        kizuna_contract_media::BEGIN_UPLOAD => "ws.media.begin_upload",
        kizuna_contract_media::CANCEL_UPLOAD => "ws.media.cancel_upload",
        kizuna_contract_media::AUTHORIZE_DOWNLOADS => "ws.media.authorize_downloads",
        kizuna_contract_media::BEGIN_PREVIEW => "ws.media.begin_preview",
        kizuna_contract_media::FETCH_CHANNEL_FILES => "ws.media.fetch_channel_files",
        kizuna_contract_media::BEGIN_PICTURE => "ws.media.begin_picture",
        profiles::FETCH_PROFILES => "ws.identity.fetch_profiles",
        profiles::UPDATE_PROFILE => "ws.identity.update_profile",
        kizuna_contract_identity::status::SET_STATUS => "ws.identity.set_status",
        kizuna_contract_identity::presence::SET_PRESENCE => "ws.identity.set_presence",
        kizuna_contract_identity::presence::SUBSCRIBE_PRESENCE => "ws.identity.subscribe_presence",
        kizuna_contract_audit::FETCH_AUDIT_EVENTS => "ws.audit.fetch_audit_events",
        kizuna_contract_identity::preferences::FETCH_PREFERENCES => "ws.identity.fetch_preferences",
        kizuna_contract_identity::preferences::UPDATE_PREFERENCES => {
            "ws.identity.update_preferences"
        }
        kizuna_contract_identity::preferences::UPDATE_LAYOUT => "ws.identity.update_layout",
        _ => "ws.unknown",
    }
}

async fn dispatch(command: &Command, commands: &Commands) -> reply::Result {
    match command.r#type.as_str() {
        "gateway.ping" => reply::Result::Ok(Any {
            type_url: EMPTY_TYPE_URL.to_owned(),
            value: Vec::new(),
        }),
        sessions::FETCH_SESSIONS => fetch_sessions(command, commands).await,
        sessions::REVOKE_SESSION => revoke_session(command, commands).await,
        directory::FETCH_MY_WORKSPACES => fetch_my_workspaces(command, commands).await,
        directory::CREATE_WORKSPACE => create_workspace(command, commands).await,
        directory::CREATE_INVITE => create_invite(command, commands).await,
        directory::FETCH_INVITES => fetch_invites(command, commands).await,
        directory::REVOKE_INVITE => revoke_invite(command, commands).await,
        directory::ACCEPT_INVITE => accept_invite(command, commands).await,
        directory::INVITE_MEMBERS => invitees::invite_members(command, commands).await,
        directory::FETCH_MY_INVITES => invitees::fetch_my_invites(command, commands).await,
        directory::DECLINE_INVITE => invitees::decline_invite(command, commands).await,
        kizuna_contract_identity::people::SEARCH_PEOPLE => {
            invitees::search_people(command, commands).await
        }
        directory::FETCH_MEMBERS => people::fetch_members(command, commands).await,
        directory::REORDER_WORKSPACES => people::reorder_workspaces(command, commands).await,
        directory::LEAVE_WORKSPACE => people::leave_workspace(command, commands).await,
        directory::KICK_MEMBER => people::kick_member(command, commands).await,
        directory::UPDATE_WORKSPACE => overview::update_workspace(command, commands).await,
        directory::TRANSFER_OWNERSHIP => overview::transfer_ownership(command, commands).await,
        kizuna_contract_messaging::stats::FETCH_WORKSPACE_STATS => {
            overview::fetch_workspace_stats(command, commands).await
        }
        kizuna_contract_access::FETCH_ROLES => people::fetch_roles(command, commands).await,
        kizuna_contract_access::SET_CHANNEL_ACCESS => {
            channel_access::set_channel_access(command, commands).await
        }
        kizuna_contract_access::REMOVE_CHANNEL_ACCESS => {
            channel_access::remove_channel_access(command, commands).await
        }
        kizuna_contract_access::channel_access::FETCH_CHANNEL_ACCESS => {
            channel_access::fetch_channel_access(command, commands).await
        }
        kizuna_contract_access::channel_access::MUTE_MEMBER => {
            channel_access::mute_member(command, commands).await
        }
        kizuna_contract_access::channel_access::UNMUTE_MEMBER => {
            channel_access::unmute_member(command, commands).await
        }
        kizuna_contract_access::permissions::FETCH_EFFECTIVE_PERMISSIONS => {
            permissions::fetch_effective_permissions(command, commands).await
        }
        kizuna_contract_access::roles::CREATE_ROLE => roles::create_role(command, commands).await,
        kizuna_contract_access::roles::UPDATE_ROLE => roles::update_role(command, commands).await,
        kizuna_contract_access::roles::REORDER_ROLES => {
            roles::reorder_roles(command, commands).await
        }
        kizuna_contract_access::roles::DELETE_ROLE => roles::delete_role(command, commands).await,
        kizuna_contract_access::roles::SET_MEMBER_ROLES => {
            roles::set_member_roles(command, commands).await
        }
        kizuna_contract_access::roles::GRANT => roles::grant(command, commands).await,
        kizuna_contract_access::roles::REVOKE => roles::revoke(command, commands).await,
        kizuna_contract_access::moderation::BAN_MEMBER => {
            moderation::ban_member(command, commands).await
        }
        kizuna_contract_access::moderation::UNBAN_MEMBER => {
            moderation::unban_member(command, commands).await
        }
        kizuna_contract_access::moderation::TIMEOUT_MEMBER => {
            moderation::timeout_member(command, commands).await
        }
        kizuna_contract_access::moderation::END_TIMEOUT => {
            moderation::end_timeout(command, commands).await
        }
        kizuna_contract_access::moderation::FETCH_BANS => {
            moderation::fetch_bans(command, commands).await
        }
        kizuna_contract_access::moderation::FETCH_AUTOMOD_RULES => {
            moderation::fetch_automod_rules(command, commands).await
        }
        kizuna_contract_access::moderation::UPDATE_AUTOMOD => {
            moderation::update_automod(command, commands).await
        }
        kizuna_contract_access::screening::FETCH_RULES_SCREENING => {
            screening::fetch_rules_screening(command, commands).await
        }
        kizuna_contract_access::screening::UPDATE_RULES_SCREENING => {
            screening::update_rules_screening(command, commands).await
        }
        kizuna_contract_access::screening::AGREE_TO_RULES => {
            screening::agree_to_rules(command, commands).await
        }
        directory::discover::DISCOVER_WORKSPACES => {
            discover::discover_workspaces(command, commands).await
        }
        directory::discover::PREVIEW_WORKSPACE => {
            discover::preview_workspace(command, commands).await
        }
        directory::discover::JOIN_WORKSPACE => discover::join_workspace(command, commands).await,
        directory::discover::SET_DISCOVER_HIDDEN => {
            discover::set_discover_hidden(command, commands).await
        }
        directory::discover::FETCH_DISCOVER_HIDDEN => {
            discover::fetch_discover_hidden(command, commands).await
        }
        kizuna_contract_compliance::REQUEST_DATA_EXPORT => {
            compliance::request_data_export(command, commands).await
        }
        kizuna_contract_compliance::FETCH_DATA_REQUESTS => {
            compliance::fetch_data_requests(command, commands).await
        }
        kizuna_contract_compliance::REQUEST_ACCOUNT_ERASURE => {
            compliance::request_account_erasure(command, commands).await
        }
        kizuna_contract_compliance::CANCEL_ACCOUNT_ERASURE => {
            compliance::cancel_account_erasure(command, commands).await
        }
        messaging::held::FETCH_HELD_MESSAGES => {
            moderation::fetch_held_messages(command, commands).await
        }
        messaging::held::REVIEW_HELD_MESSAGE => {
            moderation::review_held_message(command, commands).await
        }
        readstate::MARK_READ => read::mark_read(command, commands).await,
        readstate::FETCH_READ_STATES => read::fetch_read_states(command, commands).await,
        readstate::SET_NOTIFICATION_PREFS => read::set_notification_prefs(command, commands).await,
        readstate::FETCH_NOTIFICATION_PREFS => {
            read::fetch_notification_prefs(command, commands).await
        }
        readstate::FETCH_NOTIFICATIONS => read::fetch_notifications(command, commands).await,
        readstate::SET_NOTIFICATIONS_READ => read::set_notifications_read(command, commands).await,
        conversation::FETCH_CHANNELS => fetch_channels(command, commands).await,
        conversation::FETCH_COMMON_CHANNELS => {
            profile::fetch_common_channels(command, commands).await
        }
        conversation::CREATE_CHANNEL => create_channel(command, commands).await,
        conversation::CREATE_CATEGORY => create_category(command, commands).await,
        conversation::joining::BROWSE_CHANNELS => joining::browse_channels(command, commands).await,
        conversation::joining::JOIN_CHANNEL => joining::join_channel(command, commands).await,
        conversation::joining::LEAVE_CHANNEL => joining::leave_channel(command, commands).await,
        conversation::joining::HIDE_CHANNEL => joining::hide_channel(command, commands).await,
        conversation::settings::UPDATE_CHANNEL => {
            channel_settings::update_channel(command, commands).await
        }
        conversation::details::FETCH_CHANNEL_DETAILS => {
            channel_settings::fetch_channel_details(command, commands).await
        }
        conversation::settings::ARCHIVE_CHANNEL => {
            channel_settings::archive_channel(command, commands).await
        }
        conversation::OPEN_DM => dms::open_dm(command, commands).await,
        conversation::FETCH_DMS => dms::fetch_dms(command, commands).await,
        conversation::search::SEARCH_CHANNELS => switcher::search_channels(command, commands).await,
        messaging::search::SEARCH_MESSAGES => switcher::search_messages(command, commands).await,
        conversation::group_dms::ADD_TO_GROUP_DM => {
            group_dms::add_to_group_dm(command, commands).await
        }
        conversation::group_dms::RENAME_GROUP_DM => {
            group_dms::rename_group_dm(command, commands).await
        }
        conversation::group_dms::LEAVE_GROUP_DM => {
            group_dms::leave_group_dm(command, commands).await
        }
        conversation::threads::CREATE_THREAD => threads::create_thread(command, commands).await,
        conversation::threads::SET_THREAD_FOLLOWING => {
            threads::set_thread_following(command, commands).await
        }
        conversation::threads::FETCH_FOLLOWED_THREADS => {
            threads::fetch_followed_threads(command, commands).await
        }
        conversation::forums::FETCH_FORUM_POSTS => {
            forums::fetch_forum_posts(command, commands).await
        }
        conversation::forums::SET_FORUM_TAGS => forums::set_forum_tags(command, commands).await,
        conversation::forums::UPDATE_FORUM_POST => {
            forums::update_forum_post(command, commands).await
        }
        messaging::SUBSCRIBE_CHANNELS => subscribe_channels(command, commands).await,
        messaging::SEND_MESSAGE => send_message(command, commands).await,
        messaging::FETCH_HISTORY => fetch_history(command, commands).await,
        messaging::FETCH_CHANNEL_DELTAS => fetch_channel_deltas(command, commands).await,
        messaging::reactions::ADD_REACTION => reactions::react(command, commands, true).await,
        messaging::typing::START_TYPING => typing::start_typing(command, commands).await,
        messaging::reactions::REMOVE_REACTION => reactions::react(command, commands, false).await,
        messaging::reactions::FETCH_REACTIONS => {
            reactions::fetch_reactions(command, commands).await
        }
        messaging::edits::EDIT_MESSAGE => edits::edit_message(command, commands).await,
        messaging::edits::DELETE_MESSAGE => edits::delete_message(command, commands).await,
        messaging::edits::FETCH_REVISIONS => edits::fetch_revisions(command, commands).await,
        messaging::pins::PIN_MESSAGE => pins::pin(command, commands, true).await,
        messaging::pins::UNPIN_MESSAGE => pins::pin(command, commands, false).await,
        messaging::pins::FETCH_PINS => pins::fetch_pins(command, commands).await,
        messaging::saved::SET_SAVED => pins::set_saved(command, commands).await,
        messaging::saved::FETCH_SAVED => pins::fetch_saved(command, commands).await,
        messaging::scheduled::SCHEDULE_MESSAGE
        | messaging::scheduled::RESCHEDULE_MESSAGE
        | messaging::scheduled::CANCEL_SCHEDULED_MESSAGE => {
            pins::scheduled(command, commands).await
        }
        messaging::scheduled::FETCH_SCHEDULED => pins::fetch_scheduled(command, commands).await,
        messaging::drafts::UPDATE_DRAFT => drafts::update_draft(command, commands).await,
        messaging::drafts::FETCH_DRAFTS => drafts::fetch_drafts(command, commands).await,
        messaging::drafts::FETCH_DRAFT => drafts::fetch_draft(command, commands).await,
        kizuna_contract_media::BEGIN_UPLOAD => files::begin_upload(command, commands).await,
        kizuna_contract_media::CANCEL_UPLOAD => files::cancel_upload(command, commands).await,
        kizuna_contract_media::AUTHORIZE_DOWNLOADS => {
            files::authorize_downloads(command, commands).await
        }
        kizuna_contract_media::BEGIN_PREVIEW => files::begin_preview(command, commands).await,
        kizuna_contract_media::FETCH_CHANNEL_FILES => {
            files::fetch_channel_files(command, commands).await
        }
        kizuna_contract_media::BEGIN_PICTURE => files::begin_picture(command, commands).await,
        profiles::FETCH_PROFILES => profile::fetch_profiles(command, commands).await,
        profiles::UPDATE_PROFILE => profile::update_profile(command, commands).await,
        kizuna_contract_identity::status::SET_STATUS => {
            profile::set_status(command, commands).await
        }
        kizuna_contract_identity::presence::SET_PRESENCE => {
            presence::set_presence(command, commands)
        }
        kizuna_contract_identity::presence::SUBSCRIBE_PRESENCE => {
            presence::subscribe_presence(command, commands).await
        }
        kizuna_contract_audit::FETCH_AUDIT_EVENTS => {
            audit::fetch_audit_events(command, commands).await
        }
        kizuna_contract_identity::preferences::FETCH_PREFERENCES => {
            prefs::fetch_preferences(command, commands).await
        }
        kizuna_contract_identity::preferences::UPDATE_PREFERENCES => {
            prefs::update_preferences(command, commands).await
        }
        kizuna_contract_identity::preferences::UPDATE_LAYOUT => {
            prefs::update_layout(command, commands).await
        }
        other => {
            let e = new_error(ErrorCode::Unavailable, "This server can't do that yet", 0);
            tracing::info!(
                command = %super::truncated_to(other, MAX_TYPE_LEN),
                error_id = %e.error_id,
                "command not available yet"
            );
            reply::Result::Error(e)
        }
    }
}

/// The signed-in person, or the error a signed-out app gets.
fn signed_in(commands: &Commands) -> Result<Caller, reply::Result> {
    commands.caller.ok_or_else(|| {
        reply::Result::Error(new_error(ErrorCode::Unauthenticated, "Sign in first.", 0))
    })
}

fn invalid(why: &str) -> reply::Result {
    reply::Result::Error(new_error(ErrorCode::Invalid, why, 0))
}

/// The command's idempotency key (slice 6.3): none, or 16 bytes.
fn key_of(command: &Command) -> Result<Option<workspaces::Key>, reply::Result> {
    workspaces::key(&command.idempotency_key, &command.r#type, &command.payload)
        .map_err(|err| refused(&err))
}

/// Counts a command answered from its idempotency key.
fn replayed(command: &Command, again: bool) {
    if again {
        metrics::replayed(handler_name(&command.r#type));
    }
}

/// A module's error as the client sees it (details only in the log).
fn failed(err: &kizuna_module_identity::Error) -> reply::Result {
    let code = match err.code() {
        kizuna_contract_identity::ErrorCode::Unauthenticated => ErrorCode::Unauthenticated,
        kizuna_contract_identity::ErrorCode::Invalid => ErrorCode::Invalid,
        kizuna_contract_identity::ErrorCode::RateLimited => ErrorCode::RateLimited,
        kizuna_contract_identity::ErrorCode::Unavailable => ErrorCode::Unavailable,
        _ => ErrorCode::Internal,
    };
    let e = new_error(code, &err.message(), 0);
    tracing::error!(error = %err, error_id = %e.error_id, "identity command failed");
    reply::Result::Error(e)
}

/// `identity.fetch_sessions`: the person's sessions; those with a
/// connection open here are active now.
async fn fetch_sessions(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if sessions::FetchSessions::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    let mut list = match commands
        .identity
        .fetch_sessions(caller.principal, caller.session)
        .await
    {
        Ok(list) => list,
        Err(err) => return failed(&err),
    };
    let connected = commands.sessions.connected(caller.principal);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    for s in &mut list {
        if uuid::Uuid::from_slice(&s.id).is_ok_and(|id| connected.contains(&id)) {
            s.last_seen_at_ms = now_ms;
        }
    }
    reply::Result::Ok(Any {
        type_url: sessions::SESSION_LIST_TYPE.to_owned(),
        value: sessions::SessionList { sessions: list }.encode_to_vec(),
    })
}

/// `identity.revoke_session`: one session, or every other one.
async fn revoke_session(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = sessions::RevokeSession::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let target = match asked.target {
        Some(sessions::Target::SessionId(id)) => match uuid::Uuid::from_slice(&id) {
            Ok(id) => RevokeTarget::One(id),
            Err(_) => return invalid("That isn't a session."),
        },
        Some(sessions::Target::AllOthers(true)) => RevokeTarget::AllOthers,
        Some(sessions::Target::AllOthers(false)) | None => {
            return invalid("Say which sessions to sign out.");
        }
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .revoke_sessions_once(caller.principal, caller.session, target, key)
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            reply::Result::Ok(Any {
                type_url: sessions::SESSIONS_REVOKED_TYPE.to_owned(),
                value: done.value.encode_to_vec(),
            })
        }
        Err(workspaces::Error::Unavailable(why)) => {
            let e = new_error(
                ErrorCode::Unavailable,
                "Sessions can't be reached right now. Try again shortly.",
                0,
            );
            tracing::error!(error = %why, error_id = %e.error_id, "revoking sessions failed");
            reply::Result::Error(e)
        }
        Err(err) => refused(&err),
    }
}

/// A workspace error as the client sees it (details only in the log).
fn refused(err: &workspaces::Error) -> reply::Result {
    let e = match err {
        workspaces::Error::Forbidden(why) => new_error(ErrorCode::Forbidden, why, 0),
        workspaces::Error::NotFound(why) => new_error(ErrorCode::NotFound, why, 0),
        workspaces::Error::Invalid(why) => new_error(ErrorCode::Invalid, why, 0),
        workspaces::Error::Unavailable(_) => new_error(
            ErrorCode::Unavailable,
            "Workspaces can't be reached right now. Try again shortly.",
            0,
        ),
        workspaces::Error::Down(shown, _) => new_error(ErrorCode::Unavailable, shown, 0),
        workspaces::Error::Slowed(why, after) => new_error(ErrorCode::RateLimited, why, *after),
    };
    match err {
        workspaces::Error::Unavailable(why) => {
            tracing::error!(error = %why, error_id = %e.error_id, "workspace command failed");
        }
        workspaces::Error::Down(_, why) => {
            tracing::warn!(error = %why, error_id = %e.error_id, "workspace command refused");
        }
        _ => {}
    }
    reply::Result::Error(e)
}

/// `directory.fetch_my_workspaces`: the person's workspaces, and whether
/// they may create one.
async fn fetch_my_workspaces(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if directory::FetchMyWorkspaces::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands.workspaces.mine(caller.principal).await {
        Ok(mine) => reply::Result::Ok(Any {
            type_url: directory::MY_WORKSPACES_TYPE.to_owned(),
            value: mine.encode_to_vec(),
        }),
        Err(err) => refused(&err),
    }
}

/// `directory.create_workspace`: a workspace owned by the caller; their
/// other connections hear `directory.workspace_created`.
async fn create_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::CreateWorkspace::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let kind = directory::Kind::try_from(asked.kind).unwrap_or(directory::Kind::Team);
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_once(caller.principal, &asked.name, kind, key)
        .await
    {
        Ok(done) if done.replayed => {
            replayed(command, true);
            ok(directory::WORKSPACE_TYPE, done.value.encode_to_vec())
        }
        Ok(workspaces::Done { value: made, .. }) => {
            let payload: Arc<[u8]> = directory::WorkspaceCreated {
                workspace: Some(made.clone()),
            }
            .encode_to_vec()
            .into();
            commands.sessions.push_to(
                caller.principal,
                caller.session,
                &super::registry::Push {
                    kind: directory::WORKSPACE_CREATED,
                    payload,
                    at: None,
                },
            );
            reply::Result::Ok(Any {
                type_url: directory::WORKSPACE_TYPE.to_owned(),
                value: made.encode_to_vec(),
            })
        }
        Err(err) => refused(&err),
    }
}

fn ok(type_url: &str, value: Vec<u8>) -> reply::Result {
    reply::Result::Ok(Any {
        type_url: type_url.to_owned(),
        value,
    })
}

/// `directory.create_invite`: a new invite link (manage_invites).
async fn create_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::CreateInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_invite_once(
            caller.principal,
            &asked.workspace_id,
            asked.expires_in_s,
            asked.max_uses,
            key,
        )
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            ok(directory::INVITE_TYPE, done.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.fetch_invites`: a workspace's invites that still work.
async fn fetch_invites(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::FetchInvites::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .invites(caller.principal, &asked.workspace_id)
        .await
    {
        Ok(list) => ok(directory::INVITES_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.revoke_invite`: stops an invite at once.
async fn revoke_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::RevokeInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .revoke_invite_once(caller.principal, &asked.workspace_id, &asked.code, key)
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            ok(directory::INVITE_TYPE, done.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.accept_invite`: joins the invite's workspace; the joiner's
/// other connections hear `directory.member_joined`, and the members who
/// can see #general that it moved on ("joined", slice 6.1).
async fn accept_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::AcceptInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    let done = commands
        .workspaces
        .accept_invite_once(caller.principal, &asked.code, key)
        .await;
    discover::joined(command, commands, caller, done).await
}

/// `conversation.fetch_channels`: a workspace's categories and the
/// channels the caller can see (members only).
async fn fetch_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::FetchChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channels(caller.principal, &asked.workspace_id)
        .await
    {
        Ok(list) => ok(conversation::CHANNELS_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `conversation.create_channel` (create_channels): the members who can
/// see it hear `conversation.channel_created`, on every connection but the
/// creator's own.
async fn create_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::CreateChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_channel_once(caller.principal, &asked, key)
        .await
    {
        Ok(made) => {
            replayed(command, made.replayed);
            // Others haven't joined it (a team, 5.2): the event says so;
            // the creator's other sessions also hear they're in it.
            // A private channel's audience is its people: in it.
            let mut theirs = made.value.clone();
            theirs.joined = made.value.is_private && made.value.joined;
            // In an announcement channel only some of them may post.
            let posting = commands
                .workspaces
                .posts_in(caller.principal, &made.value, &made.audience)
                .await;
            let (posting, reading): (Vec<_>, Vec<_>) = made
                .audience
                .iter()
                .copied()
                .partition(|p| posting.contains(p));
            for (people, can_post) in [(posting, true), (reading, false)] {
                if people.is_empty() {
                    continue;
                }
                theirs.can_post = can_post;
                let payload: Arc<[u8]> = conversation::ChannelCreated {
                    channel: Some(theirs.clone()),
                }
                .encode_to_vec()
                .into();
                commands.sessions.push_to_each(
                    &people,
                    caller.session,
                    &super::registry::Push {
                        kind: conversation::CHANNEL_CREATED,
                        payload,
                        at: None,
                    },
                );
            }
            if made.value.joined && !made.value.is_private && !made.replayed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &super::registry::Push::new(
                        conversation::joining::CHANNEL_MEMBER_ADDED,
                        made.value.encode_to_vec(),
                    ),
                );
            }
            ok(conversation::CHANNEL_TYPE, made.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.create_category` (manage_channels): every member hears
/// `conversation.category_created`, on every connection but the creator's
/// own.
async fn create_category(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::CreateCategory::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_category_once(caller.principal, &asked, key)
        .await
    {
        Ok(made) => {
            replayed(command, made.replayed);
            let payload: Arc<[u8]> = conversation::CategoryCreated {
                category: Some(made.value.clone()),
            }
            .encode_to_vec()
            .into();
            commands.sessions.push_to_each(
                &made.audience,
                caller.session,
                &super::registry::Push {
                    kind: conversation::CATEGORY_CREATED,
                    payload,
                    at: None,
                },
            );
            ok(conversation::CATEGORY_TYPE, made.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.subscribe_channels`: the connection hears exactly the
/// channels asked for that the caller can see; the rest are listed as
/// refused.
async fn subscribe_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::SubscribeChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .subscribable(caller.principal, &asked.channel_ids)
        .await
    {
        Ok((allowed, answer)) => {
            commands.sessions.subscribe(commands.connection, &allowed);
            ok(messaging::SUBSCRIBED_TYPE, answer.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.send_message` (post): committed, then answered
/// `MessageSent`; the channel's subscribers (this connection included)
/// hear `messaging.message_posted` after the reply, and the members who
/// can see it `messaging.channel_head_advanced`.
///
/// With an `idempotency_key` (slice 6.3) a retry gets the first answer and
/// nothing is sent or delivered again.
async fn send_message(command: &Command, commands: &Commands) -> reply::Result {
    let started = std::time::Instant::now();
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::SendMessage::decode(command.payload.as_slice()) else {
        metrics::sent("invalid", started.elapsed());
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => {
            metrics::sent("invalid", started.elapsed());
            return refused;
        }
    };
    match commands
        .workspaces
        .send_message_once(caller.principal, &asked, key)
        .await
    {
        Ok(workspaces::Sent::New(posted)) => {
            metrics::sent("sent", started.elapsed());
            channels::deliver(commands.here(), &posted).await;
            ok(messaging::MESSAGE_SENT_TYPE, posted.sent().encode_to_vec())
        }
        Ok(workspaces::Sent::Held(sent)) => {
            // Held by automod (10.4): nobody else hears it yet.
            metrics::sent("held", started.elapsed());
            ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
        }
        Ok(workspaces::Sent::Again(sent)) => {
            // Sent before with this key: the same answer, nothing again.
            metrics::sent("replayed", started.elapsed());
            replayed(command, true);
            ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
        }
        Err(err) => {
            let outcome = match err {
                workspaces::Error::Invalid(_) => "invalid",
                workspaces::Error::Forbidden(_) | workspaces::Error::NotFound(_) => "refused",
                workspaces::Error::Down(..) => "down",
                workspaces::Error::Slowed(..) => "slowed",
                workspaces::Error::Unavailable(_) => "failed",
            };
            metrics::sent(outcome, started.elapsed());
            refused(&err)
        }
    }
}

/// `messaging.fetch_history` (see): a page of the channel, oldest first,
/// opened; a message whose key is destroyed comes back `unreadable`.
async fn fetch_history(command: &Command, commands: &Commands) -> reply::Result {
    let started = std::time::Instant::now();
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchHistory::decode(command.payload.as_slice()) else {
        metrics::history("invalid", started.elapsed(), 0);
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_history(caller.principal, &asked)
        .await
    {
        Ok(page) => {
            let unreadable = page.messages.iter().filter(|m| m.unreadable).count();
            let reply = ok(messaging::HISTORY_TYPE, page.encode_to_vec());
            metrics::history("read", started.elapsed(), unreadable);
            reply
        }
        Err(err) => {
            let outcome = match err {
                workspaces::Error::Invalid(_) => "invalid",
                workspaces::Error::Forbidden(_) => "refused",
                workspaces::Error::NotFound(_) => "not_found",
                workspaces::Error::Down(..) => "down",
                workspaces::Error::Slowed(..) => "slowed",
                workspaces::Error::Unavailable(_) => "failed",
            };
            metrics::history(outcome, started.elapsed(), 0);
            refused(&err)
        }
    }
}

/// `messaging.fetch_channel_deltas` (slice 2.4): what changed past the
/// app's cursors, in one round trip.
async fn fetch_channel_deltas(command: &Command, commands: &Commands) -> reply::Result {
    let started = std::time::Instant::now();
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchChannelDeltas::decode(command.payload.as_slice()) else {
        metrics::resync("invalid", started.elapsed(), (0, 0, 0));
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channel_deltas(caller.principal, &asked)
        .await
    {
        Ok(deltas) => {
            let reloads = deltas.channels.iter().filter(|d| d.reload).count();
            let filled = deltas
                .channels
                .iter()
                .filter(|d| !d.messages.is_empty())
                .count();
            let heads = deltas.channels.len() - reloads - filled;
            let reply = ok(messaging::CHANNEL_DELTAS_TYPE, deltas.encode_to_vec());
            metrics::resync("read", started.elapsed(), (filled, reloads, heads));
            reply
        }
        Err(err) => {
            let outcome = match err {
                workspaces::Error::Invalid(_) => "invalid",
                workspaces::Error::Down(..) => "down",
                workspaces::Error::Slowed(..) => "slowed",
                _ => "failed",
            };
            metrics::resync(outcome, started.elapsed(), (0, 0, 0));
            refused(&err)
        }
    }
}

fn new_error(code: ErrorCode, message: &str, retry_after_ms: u32) -> Error {
    Error {
        code: code.into(),
        message: message.to_owned(),
        retry_after_ms,
        error_id: uuid::Uuid::now_v7().simple().to_string(),
    }
}

pub(super) fn error(req_id: u64, code: ErrorCode, message: &str, retry_after_ms: u32) -> Reply {
    Reply {
        req_id,
        result: Some(reply::Result::Error(new_error(
            code,
            message,
            retry_after_ms,
        ))),
    }
}
