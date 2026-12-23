//! Access's commands about one channel (C20): who sees, posts in and
//! manages it (its list), and who is muted there.

use kizuna_client_core::backend::{
    AccessCommand, AccessLevel, AccessReply, ChannelAccess, ChannelAccessChange, ChannelId,
    ChannelKind, ChannelMute, ConversationCommand, ConversationReply, ErrorCode, MuteFor, PersonId,
    Subject, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_access::{self as access, channel_access, roles};
use kizuna_contract_conversation::joining;

use super::roles::{permissions_changed, role_named, roles_of};
use super::{channel_named, channels, create, joined_theirs, sorted, unknown, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "set_channel_access",
        covers: &[access::SET_CHANNEL_ACCESS],
        run: set_channel_access,
    },
    Scenario {
        name: "remove_channel_access",
        covers: &[access::REMOVE_CHANNEL_ACCESS],
        run: remove_channel_access,
    },
    Scenario {
        name: "fetch_channel_access",
        covers: &[channel_access::FETCH_CHANNEL_ACCESS],
        run: fetch_channel_access,
    },
    Scenario {
        name: "mute_member",
        covers: &[channel_access::MUTE_MEMBER],
        run: mute_member,
    },
    Scenario {
        name: "unmute_member",
        covers: &[channel_access::UNMUTE_MEMBER],
        run: unmute_member,
    },
];

/// A new channel of the person's in `workspace` named `name`: private
/// (with `members` in it) or not.
fn made(
    w: &mut dyn World,
    workspace: WorkspaceId,
    name: &str,
    private: Option<Vec<PersonId>>,
) -> Result<ChannelId, Failure> {
    let made = w.me().conversation(ConversationCommand::CreateChannel {
        workspace,
        name: name.into(),
        kind: ChannelKind::Text,
        category: None,
        private: private.is_some(),
        topic: String::new(),
        members: private.unwrap_or_default(),
    })?;
    Ok(want!(made, ConversationReply::ChannelCreated(c) => c.id))
}

/// `channel`'s list, as its managers read it.
fn list_of(w: &mut dyn World, channel: ChannelId) -> Result<ChannelAccess, Failure> {
    let got = w
        .me()
        .access(AccessCommand::FetchChannelAccess { channel })?;
    Ok(want!(got, AccessReply::ChannelAccess(c) => c))
}

/// `list`'s entries, in an order of their own (the server's isn't the
/// point).
fn entries(list: &ChannelAccess) -> Vec<(Subject, AccessLevel, Option<i64>)> {
    sorted(
        list.entries
            .iter()
            .map(|e| (e.who, e.level, e.until_ms))
            .collect(),
    )
}

/// `who` in `channel` at `level`, for good.
fn set(channel: ChannelId, who: Subject, level: AccessLevel) -> AccessCommand {
    AccessCommand::SetChannelAccess {
        channel,
        to: who,
        level,
        until_ms: None,
    }
}

/// What a change to a list answered.
fn changed(w: &mut dyn World, command: AccessCommand) -> Result<ChannelAccessChange, Failure> {
    let got = w.me().access(command)?;
    Ok(want!(got, AccessReply::ChannelAccessChanged(c) => c))
}

fn mute(channel: ChannelId, person: PersonId, reason: &str) -> AccessCommand {
    AccessCommand::MuteMember {
        channel,
        person,
        duration: MuteFor::Hour,
        reason: reason.into(),
    }
}

fn muted(w: &mut dyn World, command: AccessCommand) -> Result<ChannelMute, Failure> {
    let got = w.me().access(command)?;
    Ok(want!(got, AccessReply::Mute(m) => m))
}

fn set_channel_access(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let all = roles_of(w, team.id)?;
    let (moderator, member) = (role_named(&all, "Moderator")?, role_named(&all, "Member")?);
    let plans = made(w, team.id, "plans", Some(Vec::new()))?;
    let stranger = w.stranger()?;
    w.me().refused(
        set(plans, Subject::Person(stranger.id), AccessLevel::Post),
        ErrorCode::Invalid,
        access::NOT_THEIR_WORKSPACE,
    )?;
    w.me().refused(
        set(plans, Subject::Role(unknown()), AccessLevel::Post),
        ErrorCode::NotFound,
        roles::NO_SUCH_ROLE,
    )?;
    // The end is checked first.
    w.me().refused(
        AccessCommand::SetChannelAccess {
            channel: unknown(),
            to: Subject::Person(them.id),
            level: AccessLevel::Post,
            until_ms: Some(1),
        },
        ErrorCode::Invalid,
        roles::BAD_UNTIL,
    )?;
    w.me().refused(
        set(unknown(), Subject::Person(them.id), AccessLevel::Post),
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )?;
    let them_in = changed(w, set(plans, Subject::Person(them.id), AccessLevel::Post))?;
    same!(
        them_in,
        ChannelAccessChange {
            workspace: team.id,
            channel: plans,
            who: Subject::Person(them.id),
            level: Some(AccessLevel::Post),
            member_count: 2,
            until_ms: None,
            is_private: true,
        },
        "they post there now: two people in it"
    );
    // Only adding: whoever is on the list keeps their level.
    for (person, level) in [(them.id, AccessLevel::Post), (me, AccessLevel::Manage)] {
        let add = AccessCommand::AddToChannel {
            channel: plans,
            person,
            level: AccessLevel::See,
        };
        let kept = changed(w, add)?;
        same!(
            (kept.level, kept.member_count),
            (Some(level), 2),
            "added again: as they were"
        );
    }
    // A role's place on a list may change what everyone may do.
    let moderators = changed(w, set(plans, Subject::Role(moderator), AccessLevel::See))?;
    same!(
        (
            moderators.who,
            moderators.level,
            moderators.is_private,
            moderators.member_count
        ),
        (Subject::Role(moderator), Some(AccessLevel::See), true, 2),
        "Moderators see it (none yet); still private"
    );
    permissions_changed(w, team.id)?;
    let open = changed(w, set(plans, Subject::Role(member), AccessLevel::See))?;
    same!(
        (open.who, open.is_private),
        (Subject::Role(member), false),
        "everyone seeing it makes it public"
    );
    permissions_changed(w, team.id)?;
    same!(
        entries(&list_of(w, plans)?),
        sorted(vec![
            (Subject::Person(me), AccessLevel::Manage, None),
            (Subject::Person(them.id), AccessLevel::Post, None),
            (Subject::Role(moderator), AccessLevel::See, None),
            (Subject::Role(member), AccessLevel::See, None),
        ]),
        "its list"
    );
    // In someone else's team: a member doesn't manage its channels; an
    // Admin does, but not the owner's place in them.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, theirs.id)?, "general")?;
    let owner = set(general, Subject::Person(theirs.owner_id), AccessLevel::See);
    w.me().refused(
        owner.clone(),
        ErrorCode::Forbidden,
        access::NO_MANAGE_CHANNEL,
    )?;
    w.make_admin(theirs.id, me)?;
    w.me()
        .refused(owner, ErrorCode::Forbidden, access::ACCESS_ABOVE)
}

fn remove_channel_access(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let plans = made(w, team.id, "plans", Some(vec![them.id]))?;
    same!(
        entries(&list_of(w, plans)?),
        sorted(vec![
            (Subject::Person(me), AccessLevel::Manage, None),
            (Subject::Person(them.id), AccessLevel::Post, None),
        ]),
        "its maker manages it; those named post"
    );
    let out = || AccessCommand::RemoveChannelAccess {
        channel: plans,
        from: Subject::Person(them.id),
    };
    let removed = changed(w, out())?;
    same!(
        removed,
        ChannelAccessChange {
            workspace: team.id,
            channel: plans,
            who: Subject::Person(them.id),
            level: None,
            member_count: 1,
            until_ms: None,
            is_private: true,
        },
        "they're out"
    );
    // Not on it: the same answer, nothing changes.
    same!(changed(w, out())?, removed, "out already");
    // Taking the base role off a channel makes it private.
    let member = role_named(&roles_of(w, team.id)?, "Member")?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    let closed = changed(
        w,
        AccessCommand::RemoveChannelAccess {
            channel: random,
            from: Subject::Role(member),
        },
    )?;
    same!(
        (closed.who, closed.level, closed.is_private),
        (Subject::Role(member), None, true),
        "only its managers see #random now"
    );
    permissions_changed(w, team.id)?;
    let stranger = w.stranger()?;
    w.me().refused(
        AccessCommand::RemoveChannelAccess {
            channel: plans,
            from: Subject::Person(stranger.id),
        },
        ErrorCode::Invalid,
        access::NOT_THEIR_WORKSPACE,
    )
}

fn fetch_channel_access(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let member = role_named(&roles_of(w, team.id)?, "Member")?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    let list = list_of(w, general)?;
    same!(
        (
            list.workspace,
            list.channel,
            list.is_private,
            list.mutes.len()
        ),
        (team.id, general, false, 0),
        "public, nobody muted"
    );
    same!(
        entries(&list),
        vec![(Subject::Role(member), AccessLevel::Post, None)],
        "everyone posts in #general"
    );
    let ideas = made(w, team.id, "ideas", None)?;
    same!(
        entries(&list_of(w, ideas)?),
        sorted(vec![
            (Subject::Role(member), AccessLevel::Post, None),
            (Subject::Person(me), AccessLevel::Manage, None),
        ]),
        "everyone posts in a new channel; its maker manages it"
    );
    // Only its managers and those who may mute there see who is in it.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_general = channel_named(&channels(w, theirs.id)?, "general")?;
    w.me().refused(
        AccessCommand::FetchChannelAccess {
            channel: their_general,
        },
        ErrorCode::Forbidden,
        channel_access::NO_SEE_ACCESS,
    )?;
    w.me().refused(
        AccessCommand::FetchChannelAccess { channel: unknown() },
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )
}

fn mute_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    // The reason first.
    w.me().refused(
        mute(
            unknown(),
            them.id,
            &"x".repeat(channel_access::REASON_MAX + 1),
        ),
        ErrorCode::Invalid,
        channel_access::REASON_TOO_LONG,
    )?;
    let stranger = w.stranger()?;
    w.me().refused(
        mute(general, stranger.id, ""),
        ErrorCode::Invalid,
        access::NOT_THEIR_WORKSPACE,
    )?;
    w.me().refused(
        mute(general, me, ""),
        ErrorCode::Forbidden,
        channel_access::MUTE_ABOVE,
    )?;
    let m = muted(w, mute(general, them.id, "  Off topic  "))?;
    same!(
        (
            m.workspace,
            m.channel,
            m.person,
            m.reason.as_str(),
            m.set_by,
            m.until_ms.is_some()
        ),
        (team.id, general, them.id, "Off topic", Some(me), true),
        "muted for an hour, why kept"
    );
    let list = list_of(w, general)?;
    same!(
        list.mutes
            .iter()
            .map(|m| (m.person, m.reason.as_str(), m.until_ms.is_some()))
            .collect::<Vec<_>>(),
        vec![(them.id, "Off topic", true)],
        "on the channel's list"
    );
    // A member of someone else's team may not.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_general = channel_named(&channels(w, theirs.id)?, "general")?;
    w.me().refused(
        mute(their_general, theirs.owner_id, ""),
        ErrorCode::Forbidden,
        channel_access::NO_MUTE,
    )
}

fn unmute_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    muted(w, mute(general, them.id, "Spam"))?;
    let unmute = || AccessCommand::UnmuteMember {
        channel: general,
        person: them.id,
    };
    let ended = muted(w, unmute())?;
    same!(
        ended,
        ChannelMute {
            workspace: team.id,
            channel: general,
            person: them.id,
            until_ms: None,
            reason: String::new(),
            set_by: Some(me),
        },
        "ended now"
    );
    same!(
        list_of(w, general)?.mutes,
        Vec::<ChannelMute>::new(),
        "nobody muted"
    );
    // Not muted: the same answer.
    same!(muted(w, unmute())?, ended, "ended already");
    w.me().refused(
        AccessCommand::UnmuteMember {
            channel: unknown(),
            person: them.id,
        },
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )
}
