//! Access's commands about what the person may do (C20): their effective
//! permissions, and rules screening (a community's newcomers agree to its
//! rules before they post).

use kizuna_client_core::backend::access::{CAPABILITIES, CHANNEL_PERMISSIONS};
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, Allowed, Because, ChannelId, ChannelKind, ConversationCommand,
    ConversationReply, EffectivePermissions, ErrorCode, RulesScreening, ScreeningChange,
    WorkspaceId, WorkspaceKind,
};
use kizuna_contract_access::{self as access, roles, screening};

use super::roles::{permissions, permissions_changed};
use super::{channel_named, channels, create, joined_theirs, sorted, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_effective_permissions",
        covers: &[access::permissions::FETCH_EFFECTIVE_PERMISSIONS],
        run: fetch_effective_permissions,
    },
    Scenario {
        name: "fetch_rules_screening",
        covers: &[screening::FETCH_RULES_SCREENING],
        run: fetch_rules_screening,
    },
    Scenario {
        name: "update_rules_screening",
        covers: &[screening::UPDATE_RULES_SCREENING],
        run: update_rules_screening,
    },
    Scenario {
        name: "agree_to_rules",
        covers: &[screening::AGREE_TO_RULES],
        run: agree_to_rules,
    },
];

/// Not allowed, and not because of anything that ends.
const NOT_GRANTED: Allowed = Allowed::No {
    because: Because::NotGranted,
    until_ms: None,
};

/// What the person may do in `channel`, in an order of its own.
fn allowed_in(p: &EffectivePermissions, channel: ChannelId) -> Result<Vec<&str>, Failure> {
    let c = p
        .channels
        .iter()
        .find(|c| c.channel == channel)
        .ok_or_else(|| Failure::new(format!("no {channel} in {p:?}")))?;
    Ok(sorted(c.allowed.iter().map(String::as_str).collect()))
}

/// `workspace`'s screening, as the person sees it.
fn screening_of(w: &mut dyn World, workspace: WorkspaceId) -> Result<RulesScreening, Failure> {
    let got = w
        .me()
        .access(AccessCommand::FetchRulesScreening { workspace })?;
    Ok(want!(got, AccessReply::Screening(s) => s))
}

/// What a change to screening, or agreeing, answered.
fn screened(w: &mut dyn World, command: AccessCommand) -> Result<RulesScreening, Failure> {
    let got = w.me().access(command)?;
    Ok(want!(got, AccessReply::Screening(s) => s))
}

fn fetch_effective_permissions(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    let mine = permissions(w, team.id)?;
    same!(
        (
            mine.workspace,
            mine.owner,
            mine.my_position,
            mine.denied.len()
        ),
        (team.id, true, roles::OWNER_POSITION, 0),
        "the owner's"
    );
    same!(
        sorted(mine.capabilities.iter().map(String::as_str).collect()),
        sorted(CAPABILITIES.to_vec()),
        "the owner may do anything (the contract's names, the server's)"
    );
    same!(
        allowed_in(&mine, general)?,
        sorted(CHANNEL_PERMISSIONS.to_vec()),
        "anything in #general too"
    );
    // A member of someone else's team may do what its members may.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_general = channel_named(&channels(w, theirs.id)?, "general")?;
    let p = permissions(w, theirs.id)?;
    same!(
        (p.owner, p.my_position),
        (false, 0),
        "a member, with no role of their own"
    );
    same!(
        sorted(p.capabilities.iter().map(String::as_str).collect()),
        sorted(vec![
            "create_channels",
            "pin_messages",
            "mention_everyone",
            "manage_invites"
        ]),
        "a team's members build it"
    );
    same!(
        (p.may("manage_roles"), p.may("manage_invites")),
        (NOT_GRANTED, Allowed::Yes),
        "why not: not granted"
    );
    same!(
        allowed_in(&p, their_general)?,
        sorted(vec!["view", "post", "react", "pin", "mention_everyone"]),
        "they post in #general"
    );
    same!(
        p.may_in(their_general, "manage"),
        NOT_GRANTED,
        "but don't manage it"
    );
    w.me().refused(
        AccessCommand::FetchEffectivePermissions {
            workspace: unknown(),
        },
        ErrorCode::Forbidden,
        access::NOT_A_MEMBER,
    )
}

fn fetch_rules_screening(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    same!(
        screening_of(w, team.id)?,
        RulesScreening {
            workspace: team.id,
            enabled: false,
            rules_channel: None,
            awaiting: false,
            agreed_at_ms: None,
        },
        "a team doesn't screen (and has no #rules)"
    );
    let community = create(w, "Club", WorkspaceKind::Community)?;
    let rules = channel_named(&channels(w, community.id)?, "rules")?;
    same!(
        screening_of(w, community.id)?,
        RulesScreening {
            workspace: community.id,
            enabled: true,
            rules_channel: Some(rules),
            awaiting: false,
            agreed_at_ms: None,
        },
        "a community screens newcomers, never its owner"
    );
    let theirs = joined_theirs(w, WorkspaceKind::Community)?;
    let their_rules = channel_named(&channels(w, theirs.id)?, "rules")?;
    same!(
        screening_of(w, theirs.id)?,
        RulesScreening {
            workspace: theirs.id,
            enabled: true,
            rules_channel: Some(their_rules),
            awaiting: true,
            agreed_at_ms: None,
        },
        "a newcomer waits to agree"
    );
    w.me().refused(
        AccessCommand::FetchRulesScreening {
            workspace: unknown(),
        },
        ErrorCode::Forbidden,
        access::NOT_A_MEMBER,
    )
}

fn update_rules_screening(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let community = create(w, "Club", WorkspaceKind::Community)?;
    let list = channels(w, community.id)?;
    let (rules, general) = (
        channel_named(&list, "rules")?,
        channel_named(&list, "general")?,
    );
    let made = w.me().conversation(ConversationCommand::CreateChannel {
        workspace: community.id,
        name: "staff".into(),
        kind: ChannelKind::Text,
        category: None,
        private: true,
        topic: String::new(),
        members: Vec::new(),
    })?;
    let staff = want!(made, ConversationReply::ChannelCreated(c) => c.id);
    let change = |enabled: Option<bool>, rules_channel: Option<Option<ChannelId>>| {
        AccessCommand::UpdateRulesScreening(ScreeningChange {
            workspace: community.id,
            enabled,
            rules_channel,
        })
    };
    // The rules go where everyone can read them.
    for channel in [staff, unknown()] {
        w.me().refused(
            change(None, Some(Some(channel))),
            ErrorCode::Invalid,
            screening::BAD_RULES_CHANNEL,
        )?;
    }
    let moved = screened(w, change(None, Some(Some(general))))?;
    same!(
        (moved.enabled, moved.rules_channel),
        (true, Some(general)),
        "the rules in #general"
    );
    let off = screened(w, change(Some(false), None))?;
    same!(
        (off.enabled, off.rules_channel),
        (false, Some(general)),
        "off; the channel kept"
    );
    let back = screened(w, change(None, Some(None)))?;
    same!(
        (back.enabled, back.rules_channel),
        (false, Some(rules)),
        "none chosen: #rules"
    );
    // Someone else's community: a member may not change it; an Admin
    // turning it off lets in those still waiting (the person among them).
    let theirs = joined_theirs(w, WorkspaceKind::Community)?;
    let stop = AccessCommand::UpdateRulesScreening(ScreeningChange {
        enabled: Some(false),
        ..ScreeningChange::of(theirs.id)
    });
    w.me()
        .refused(stop.clone(), ErrorCode::Forbidden, screening::NO_SCREENING)?;
    w.make_admin(theirs.id, me)?;
    let stopped = screened(w, stop)?;
    same!(
        (stopped.enabled, stopped.awaiting),
        (false, false),
        "off: nobody waits"
    );
    permissions_changed(w, theirs.id)
}

fn agree_to_rules(w: &mut dyn World) -> Result<(), Failure> {
    let theirs = joined_theirs(w, WorkspaceKind::Community)?;
    let general = channel_named(&channels(w, theirs.id)?, "general")?;
    let waiting = Allowed::No {
        because: Because::RulesNotAgreed,
        until_ms: None,
    };
    same!(
        (
            permissions(w, theirs.id)?.may_in(general, "post"),
            permissions(w, theirs.id)?.may_in(general, "view")
        ),
        (waiting, Allowed::Yes),
        "they read, but post once they agree"
    );
    let agree = AccessCommand::AgreeToRules {
        workspace: theirs.id,
    };
    let agreed = screened(w, agree.clone())?;
    same!(
        (
            agreed.workspace,
            agreed.enabled,
            agreed.awaiting,
            agreed.agreed_at_ms.is_some()
        ),
        (theirs.id, true, false, true),
        "agreed"
    );
    permissions_changed(w, theirs.id)?;
    same!(
        permissions(w, theirs.id)?.may_in(general, "post"),
        Allowed::Yes,
        "they post now"
    );
    // Agreed already: nothing changes.
    same!(screened(w, agree)?, agreed, "agreed already");
    // The owner is never asked.
    let mine = create(w, "Club", WorkspaceKind::Community)?;
    let owner = screened(w, AccessCommand::AgreeToRules { workspace: mine.id })?;
    same!(
        (owner.enabled, owner.awaiting, owner.agreed_at_ms),
        (true, false, None),
        "never asked"
    );
    w.me().refused(
        AccessCommand::AgreeToRules {
            workspace: unknown(),
        },
        ErrorCode::Forbidden,
        access::NOT_A_MEMBER,
    )
}
