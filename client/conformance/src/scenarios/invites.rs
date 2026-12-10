//! The directory's invite commands: links (making, listing, revoking,
//! joining by one) and personal invites (sending, the person's own,
//! declining).

use kizuna_client_core::backend::{
    DirectoryCommand, DirectoryReply, ErrorCode, InvitesSent, PersonId, PersonalInvite, Push,
    WorkspaceKind,
};
use kizuna_contract_directory as directory;
use kizuna_contract_directory::invites::{self as codes, CODE_LEN, display_code};

use super::{create, invite_link, unknown, unknown_code, why_x, with_member};
use crate::Failure;
use crate::world::{Invited, World};
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "create_invite",
        covers: &[directory::CREATE_INVITE],
        run: create_invite,
    },
    Scenario {
        name: "fetch_invites",
        covers: &[directory::FETCH_INVITES],
        run: fetch_invites,
    },
    Scenario {
        name: "revoke_invite",
        covers: &[directory::REVOKE_INVITE],
        run: revoke_invite,
    },
    Scenario {
        name: "accept_invite",
        covers: &[directory::ACCEPT_INVITE],
        run: accept_invite,
    },
    Scenario {
        name: "invite_members",
        covers: &[directory::INVITE_MEMBERS],
        run: invite_members,
    },
    Scenario {
        name: "fetch_my_invites",
        covers: &[directory::FETCH_MY_INVITES],
        run: fetch_my_invites,
    },
    Scenario {
        name: "decline_invite",
        covers: &[directory::DECLINE_INVITE],
        run: decline_invite,
    },
];

/// The server's words for an expiry or a use count not on its lists
/// (`apps/kizuna/src/workspaces/invites.rs`; the contract has no constant
/// for it).
const NOT_A_CHOICE: &str =
    "Choose how long the invite lasts and how many can use it from the lists.";

fn create_invite(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let ask = |expires_in_s, max_uses| DirectoryCommand::CreateInvite {
        workspace: team.id,
        expires_in_s,
        max_uses,
    };
    let made = want!(w.me().directory(ask(3_600, 5))?, DirectoryReply::Invite(i) => i);
    same!(
        (
            made.workspace_id,
            made.created_by,
            made.uses,
            made.max_uses,
            made.revoked
        ),
        (team.id, me, 0, Some(5), false),
        "an hour, five uses"
    );
    same!(
        made.code.len(),
        CODE_LEN,
        "its code, canonical: {}",
        made.code
    );
    let lasts = made.expires_at_ms.map(|at| at - made.created_at_ms);
    ensure!(
        lasts.is_some_and(|ms| (3_599_000..=3_601_000).contains(&ms)),
        "it lasts an hour: {lasts:?}"
    );
    let open = invite_link(w, team.id)?;
    same!(
        (open.max_uses, open.expires_at_ms),
        (None::<u32>, None::<i64>),
        "no limit, never ends"
    );
    w.me().refused(ask(7, 0), ErrorCode::Invalid, NOT_A_CHOICE)
}

fn fetch_invites(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let first = invite_link(w, team.id)?;
    let second = invite_link(w, team.id)?;
    let listed = want!(
        w.me().directory(DirectoryCommand::FetchInvites { workspace: team.id })?,
        DirectoryReply::Invites(l) => l
    );
    same!(
        listed.iter().map(|i| i.code.as_str()).collect::<Vec<_>>(),
        vec![second.code.as_str(), first.code.as_str()],
        "newest first"
    );
    Ok(())
}

fn revoke_invite(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let link = invite_link(w, team.id)?;
    let revoke = |code: String| DirectoryCommand::RevokeInvite {
        workspace: team.id,
        code,
    };
    let revoked = want!(
        w.me().directory(revoke(display_code(&link.code)))?,
        DirectoryReply::Invite(i) => i
    );
    same!(
        (revoked.code.as_str(), revoked.revoked),
        (link.code.as_str(), true),
        "revoked, by the code as people see it"
    );
    let listed = want!(
        w.me().directory(DirectoryCommand::FetchInvites { workspace: team.id })?,
        DirectoryReply::Invites(l) => l
    );
    ensure!(
        listed.iter().all(|i| i.code != link.code),
        "a revoked invite still listed: {listed:?}"
    );
    w.me()
        .refused(revoke(unknown_code()), ErrorCode::NotFound, codes::UNKNOWN)?;
    let again = want!(
        w.me().directory(revoke(link.code.clone()))?,
        DirectoryReply::Invite(i) => i
    );
    same!(again.revoked, true, "revoked again: still revoked");
    Ok(())
}

fn accept_invite(w: &mut dyn World) -> Result<(), Failure> {
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    let accept = |code: String| DirectoryCommand::AcceptInvite { code };
    let joined = want!(
        w.me().directory(accept(display_code(&theirs.code)))?,
        DirectoryReply::Joined(x) => x
    );
    same!(
        (joined.id, joined.member_count, joined.owner_id),
        (theirs.workspace, 2, theirs.owner),
        "joined {}",
        theirs.name
    );
    let again = want!(
        w.me().directory(accept(theirs.code.clone()))?,
        DirectoryReply::Joined(x) => x
    );
    same!(again.id, theirs.workspace, "in already: joined");
    w.me()
        .refused(accept(unknown_code()), ErrorCode::NotFound, codes::UNKNOWN)?;
    w.me()
        .refused(accept("x".into()), ErrorCode::Invalid, why_x())
}

fn invite_members(w: &mut dyn World) -> Result<(), Failure> {
    let (team, co) = with_member(w, WorkspaceKind::Team)?;
    let stranger = w.stranger()?;
    let nobody: PersonId = unknown();
    let invite = |people| DirectoryCommand::InviteMembers {
        workspace: team.id,
        people,
    };
    let sent = want!(
        w.me().directory(invite(vec![stranger.id, co.id, nobody]))?,
        DirectoryReply::InvitesSent(s) => s
    );
    same!(
        sent,
        InvitesSent {
            invited: vec![stranger.id],
            members: vec![co.id],
            invited_before: Vec::new(),
            not_invited: vec![nobody],
        },
        "what became of each"
    );
    let again = want!(
        w.me().directory(invite(vec![stranger.id]))?,
        DirectoryReply::InvitesSent(s) => s
    );
    same!(
        again,
        InvitesSent {
            invited_before: vec![stranger.id],
            ..InvitesSent::default()
        },
        "invited again"
    );
    w.me().refused(
        invite(Vec::new()),
        ErrorCode::Invalid,
        directory::BAD_INVITEES,
    )
}

/// The person's invite to `invited`'s workspace, as their list has it.
fn mine(w: &mut dyn World, invited: &Invited) -> Result<Option<PersonalInvite>, Failure> {
    let listed = want!(
        w.me().directory(DirectoryCommand::FetchMyInvites)?,
        DirectoryReply::MyInvites(l) => l
    );
    Ok(listed
        .into_iter()
        .find(|i| i.workspace == invited.workspace))
}

fn fetch_my_invites(w: &mut dyn World) -> Result<(), Failure> {
    let invited = w.invite_me()?;
    let it = mine(w, &invited)?
        .ok_or_else(|| Failure::new(format!("the invite to {} not listed", invited.name)))?;
    same!(
        (
            it.workspace_name.as_str(),
            it.invited_by,
            it.kind,
            it.member_count
        ),
        (invited.name.as_str(), invited.by, WorkspaceKind::Team, 1),
        "the invite"
    );
    let heard = w.me().expect_push("invite_received", |p| match p {
        Push::InviteReceived(i) if i.workspace == invited.workspace => Some(i.code.clone()),
        _ => None,
    })?;
    same!(heard, it.code, "the invite heard is the one listed");
    let joined = want!(
        w.me().directory(DirectoryCommand::AcceptInvite {
            code: it.code.clone()
        })?,
        DirectoryReply::Joined(x) => x
    );
    same!(
        (joined.id, joined.member_count),
        (invited.workspace, 2),
        "joined by it"
    );
    same!(
        mine(w, &invited)?,
        None::<PersonalInvite>,
        "used: not listed any more"
    );
    Ok(())
}

fn decline_invite(w: &mut dyn World) -> Result<(), Failure> {
    let invited = w.invite_me()?;
    let it = mine(w, &invited)?
        .ok_or_else(|| Failure::new(format!("the invite to {} not listed", invited.name)))?;
    let decline = |code: String| DirectoryCommand::DeclineInvite { code };
    let left = want!(
        w.me()
            .directory(decline(display_code(&it.code).to_lowercase()))?,
        DirectoryReply::MyInvites(l) => l
    );
    ensure!(
        left.iter().all(|i| i.workspace != invited.workspace),
        "declined, still listed: {left:?}"
    );
    let again = want!(
        w.me().directory(decline(it.code.clone()))?,
        DirectoryReply::MyInvites(l) => l
    );
    ensure!(
        again.iter().all(|i| i.workspace != invited.workspace),
        "declined again, listed: {again:?}"
    );
    w.me()
        .refused(decline("x".into()), ErrorCode::Invalid, why_x())
}
