//! The scenarios, one per command the client speaks (each named after it
//! and covering it), by context; and what several share: a workspace of
//! the person's, an invite link to it, someone in it with them, its
//! channels, messages and forum posts, ids and codes nobody has.

use kizuna_client_core::backend::{
    ChannelId, ConversationCommand, ConversationReply, DirectoryCommand, DirectoryReply, Id,
    Invite, MessageId, MessagingCommand, MessagingReply, NewPost, SendOptions, Workspace,
    WorkspaceChannels, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_directory::invites::{Parsed, code_from, parse};

use crate::Failure;
use crate::Scenario;
use crate::want;
use crate::world::{Person, World};

mod audit;
mod channel_access;
mod channels;
mod compliance;
mod conversation;
mod discover;
mod dms;
mod drafts;
mod formatted;
mod forums;
mod identity;
mod invites;
mod joining;
mod keeping;
mod media;
mod message_changes;
mod messaging;
mod moderation;
mod notify_prefs;
mod pictures;
mod pins;
mod readstate;
mod resume;
mod role_grants;
mod roles;
mod sanctions;
mod screening;
mod threads;
mod workspaces;

/// Every scenario, in the order they run.
pub(crate) fn all() -> Vec<Scenario> {
    [
        identity::SCENARIOS,
        workspaces::SCENARIOS,
        invites::SCENARIOS,
        discover::SCENARIOS,
        conversation::SCENARIOS,
        channels::SCENARIOS,
        joining::SCENARIOS,
        dms::SCENARIOS,
        messaging::SCENARIOS,
        resume::SCENARIOS,
        message_changes::SCENARIOS,
        formatted::SCENARIOS,
        pins::SCENARIOS,
        keeping::SCENARIOS,
        drafts::SCENARIOS,
        moderation::SCENARIOS,
        threads::SCENARIOS,
        forums::SCENARIOS,
        readstate::SCENARIOS,
        notify_prefs::SCENARIOS,
        media::SCENARIOS,
        pictures::SCENARIOS,
        roles::SCENARIOS,
        role_grants::SCENARIOS,
        channel_access::SCENARIOS,
        sanctions::SCENARIOS,
        screening::SCENARIOS,
        audit::SCENARIOS,
        compliance::SCENARIOS,
    ]
    .concat()
}

/// An id nobody has: on the mock (its ids are drawn from its own seed) or
/// a server (its are random).
pub(crate) fn unknown<T>() -> Id<T> {
    numbered(0)
}

/// The `n`th of a run of ids nobody has.
pub(crate) fn numbered<T>(n: usize) -> Id<T> {
    let n = u128::try_from(n).unwrap_or(0);
    Id::from_u128(0x0192_e0a0_c32c_7000_8000_0c32_0000_0000 + n)
}

/// An invite code nobody has (canonical).
pub(crate) fn unknown_code() -> String {
    code_from(*b"conform!")
}

/// Why "x" isn't an invite code, in the contract's words (the server's).
pub(crate) fn why_x() -> &'static str {
    match parse("x") {
        Parsed::Incomplete(why) | Parsed::Wrong(why) => why,
        Parsed::Code(_) => "(\"x\" read as a code)",
    }
}

/// Why `checked` was refused (the contract's words), or words no refusal
/// has.
pub(crate) fn why<T>(checked: Result<T, &'static str>) -> &'static str {
    checked.err().unwrap_or("(not refused)")
}

/// `v`, sorted (for answers whose order isn't the point).
pub(crate) fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}

/// A new workspace of the person's.
pub(crate) fn create(
    w: &mut dyn World,
    name: &str,
    kind: WorkspaceKind,
) -> Result<Workspace, Failure> {
    let made = w.me().directory(DirectoryCommand::CreateWorkspace {
        name: name.into(),
        kind,
    })?;
    Ok(want!(made, DirectoryReply::WorkspaceCreated(made) => made))
}

/// A new invite link to `workspace` that never ends (no limit on uses).
pub(crate) fn invite_link(w: &mut dyn World, workspace: WorkspaceId) -> Result<Invite, Failure> {
    let made = w.me().directory(DirectoryCommand::CreateInvite {
        workspace,
        expires_in_s: 0,
        max_uses: 0,
    })?;
    Ok(want!(made, DirectoryReply::Invite(invite) => invite))
}

/// A new workspace of the person's of `kind`, and someone who joined it
/// with its link.
pub(crate) fn with_member(
    w: &mut dyn World,
    kind: WorkspaceKind,
) -> Result<(Workspace, Person), Failure> {
    let made = create(w, "Studio", kind)?;
    let link = invite_link(w, made.id)?;
    let joined = w.joins(made.id, &link.code)?;
    Ok((made, joined))
}

/// Someone else's new workspace of `kind`, which the person has joined
/// with its link (a member, not an Admin).
pub(crate) fn joined_theirs(w: &mut dyn World, kind: WorkspaceKind) -> Result<Workspace, Failure> {
    let theirs = w.their_workspace(kind)?;
    let joined = w.me().directory(DirectoryCommand::AcceptInvite {
        code: theirs.code.clone(),
    })?;
    Ok(want!(joined, DirectoryReply::Joined(x) => x))
}

/// `workspace`'s channels as the person sees them, in sidebar order.
pub(crate) fn channels(
    w: &mut dyn World,
    workspace: WorkspaceId,
) -> Result<WorkspaceChannels, Failure> {
    let fetched = w
        .me()
        .conversation(ConversationCommand::FetchChannels { workspace })?;
    let mut list = want!(fetched, ConversationReply::Channels(list) => list);
    list.sort();
    Ok(list)
}

/// The channel named `name` in `list`.
pub(crate) fn channel_named(list: &WorkspaceChannels, name: &str) -> Result<ChannelId, Failure> {
    list.channel_named(name)
        .map(|c| c.id)
        .ok_or_else(|| Failure::new(format!("no #{name} in {list:?}")))
}

/// The person's new team's #general.
pub(crate) fn general_of_a_team(w: &mut dyn World) -> Result<ChannelId, Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    channel_named(&channels(w, team.id)?, "general")
}

/// Receive these channels' messages live.
pub(crate) fn subscribe(channels: Vec<ChannelId>) -> MessagingCommand {
    MessagingCommand::SubscribeChannels { channels }
}

/// A plain message: `text` to `channel`.
pub(crate) fn send(channel: ChannelId, text: &str) -> MessagingCommand {
    MessagingCommand::SendMessage {
        channel,
        text: text.into(),
        options: SendOptions::default(),
    }
}

/// The person says `text` in `channel`; the message's id.
pub(crate) fn say(w: &mut dyn World, channel: ChannelId, text: &str) -> Result<MessageId, Failure> {
    let sent = w.me().messaging(send(channel, text))?;
    Ok(want!(sent, MessagingReply::MessageSent { id, .. } => id))
}

/// The person starts a post titled `title` in `forum` (a forum they can
/// post in) with its first message, as the app does. The post's id (its
/// thread's).
pub(crate) fn forum_post(
    w: &mut dyn World,
    forum: ChannelId,
    title: &str,
) -> Result<ChannelId, Failure> {
    let sent = w.me().messaging(MessagingCommand::SendMessage {
        channel: forum,
        text: format!("About {title}."),
        options: SendOptions {
            new_post: Some(NewPost {
                title: title.into(),
                tags: Vec::new(),
            }),
            ..SendOptions::default()
        },
    })?;
    Ok(want!(sent, MessagingReply::MessageSent { channel, .. } => channel))
}
