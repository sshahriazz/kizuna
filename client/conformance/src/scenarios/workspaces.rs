//! The directory's workspace commands: the person's list, making one,
//! changing and handing it over, the rail's order, leaving, kicking and
//! the member list.

use kizuna_client_core::backend::{
    Departure, DirectoryCommand, DirectoryReply, ErrorCode, MemberQuery, Push, WorkspaceChange,
    WorkspaceKind, WorkspaceVisibility,
};
use kizuna_contract_directory::{self as directory, discover};

use super::{create, invite_link, joined_theirs, sorted, why, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_members_holding",
        covers: &[directory::FETCH_MEMBERS],
        run: fetch_members_holding,
    },
    Scenario {
        name: "fetch_my_workspaces",
        covers: &[directory::FETCH_MY_WORKSPACES],
        run: fetch_my_workspaces,
    },
    Scenario {
        name: "create_workspace",
        covers: &[directory::CREATE_WORKSPACE],
        run: create_workspace,
    },
    Scenario {
        name: "update_workspace",
        covers: &[directory::UPDATE_WORKSPACE],
        run: update_workspace,
    },
    Scenario {
        name: "transfer_ownership",
        covers: &[directory::TRANSFER_OWNERSHIP],
        run: transfer_ownership,
    },
    Scenario {
        name: "reorder_workspaces",
        covers: &[directory::REORDER_WORKSPACES],
        run: reorder_workspaces,
    },
    Scenario {
        name: "leave_workspace",
        covers: &[directory::LEAVE_WORKSPACE],
        run: leave_workspace,
    },
    Scenario {
        name: "kick_member",
        covers: &[directory::KICK_MEMBER],
        run: kick_member,
    },
    Scenario {
        name: "fetch_members",
        covers: &[directory::FETCH_MEMBERS],
        run: fetch_members,
    },
];

fn fetch_my_workspaces(w: &mut dyn World) -> Result<(), Failure> {
    let mine = w.me().directory(DirectoryCommand::FetchMyWorkspaces)?;
    let (list, policy) = want!(
        mine,
        DirectoryReply::MyWorkspaces { workspaces, policy } => (workspaces, policy)
    );
    ensure!(list.is_empty(), "a new person is in no workspace: {list:?}");
    ensure!(policy.may_create, "a server admin may create workspaces");
    let made = create(w, "Studio", WorkspaceKind::Team)?;
    let mine = w.me().directory(DirectoryCommand::FetchMyWorkspaces)?;
    let list = want!(mine, DirectoryReply::MyWorkspaces { workspaces, .. } => workspaces);
    same!(
        list.iter().map(|x| x.id).collect::<Vec<_>>(),
        vec![made.id],
        "the workspace made"
    );
    Ok(())
}

fn create_workspace(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "  Studio ", WorkspaceKind::Team)?;
    same!(
        (
            team.name.as_str(),
            team.kind,
            team.owner_id,
            team.member_count,
            team.visibility
        ),
        (
            "Studio",
            WorkspaceKind::Team,
            me,
            1,
            WorkspaceVisibility::Private
        ),
        "a team, the person's"
    );
    ensure!(!team.slug.is_empty(), "a slug: {team:?}");
    same!(
        team.default_channel.as_ref().map(|c| c.name.as_str()),
        Some("general"),
        "it opens on #general"
    );
    let club = create(w, "Club", WorkspaceKind::Community)?;
    same!(
        club.visibility,
        WorkspaceVisibility::Public,
        "a community is public"
    );
    w.me().refused(
        DirectoryCommand::CreateWorkspace {
            name: "   ".into(),
            kind: WorkspaceKind::Team,
        },
        ErrorCode::Invalid,
        why(directory::workspace_name("   ")),
    )
}

fn update_workspace(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let mut change = WorkspaceChange::of(team.id);
    change.name = Some("  Atelier ".into());
    change.description = Some("Where we draw.".into());
    let now = want!(
        w.me().directory(DirectoryCommand::UpdateWorkspace(change))?,
        DirectoryReply::WorkspaceUpdated(x) => x
    );
    same!(
        (
            now.id,
            now.name.as_str(),
            now.about.description.as_str(),
            now.slug.as_str()
        ),
        (team.id, "Atelier", "Where we draw.", team.slug.as_str()),
        "renamed and described (the slug stays)"
    );
    let mut public = WorkspaceChange::of(team.id);
    public.visibility = Some(WorkspaceVisibility::Public);
    w.me().refused(
        DirectoryCommand::UpdateWorkspace(public),
        ErrorCode::Invalid,
        discover::TEAMS_ARE_PRIVATE,
    )?;
    // Its other members and the person's other sessions hear it.
    w.me().expect_quiet("workspace_updated", |p| {
        matches!(p, Push::WorkspaceUpdated(_))
    })
}

fn transfer_ownership(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let link = invite_link(w, team.id)?;
    // Two people: the refused transfer is to one, the done one to the
    // other (whom the server knows to be an admin by then).
    let plain = w.joins(team.id, &link.code)?;
    let deputy = w.joins(team.id, &link.code)?;
    let to = |to| DirectoryCommand::TransferOwnership {
        workspace: team.id,
        to,
    };
    w.me()
        .refused(to(me), ErrorCode::Invalid, directory::TRANSFER_TO_YOURSELF)?;
    w.me().refused(
        to(plain.id),
        ErrorCode::Invalid,
        directory::TRANSFER_TO_ADMIN,
    )?;
    w.make_admin(team.id, deputy.id)?;
    let now = want!(
        w.me().directory(to(deputy.id))?,
        DirectoryReply::WorkspaceUpdated(x) => x
    );
    same!(
        (now.id, now.owner_id),
        (team.id, deputy.id),
        "handed to an admin"
    );
    w.me()
        .refused(to(deputy.id), ErrorCode::Forbidden, directory::OWNER_ONLY)
}

fn reorder_workspaces(w: &mut dyn World) -> Result<(), Failure> {
    let a = create(w, "Alpha", WorkspaceKind::Team)?;
    let b = create(w, "Beta", WorkspaceKind::Team)?;
    let order = |order| DirectoryCommand::ReorderWorkspaces { order };
    let now = want!(
        w.me().directory(order(vec![b.id, a.id]))?,
        DirectoryReply::WorkspaceOrder(o) => o
    );
    same!(now, vec![b.id, a.id], "as asked");
    let now = want!(
        w.me().directory(order(Vec::new()))?,
        DirectoryReply::WorkspaceOrder(o) => o
    );
    same!(
        now,
        vec![a.id, b.id],
        "none named: by when they were joined"
    );
    w.me().refused(
        order(vec![a.id, a.id]),
        ErrorCode::Invalid,
        directory::NAMED_TWICE,
    )?;
    w.me().expect_quiet("workspaces_reordered", |p| {
        matches!(p, Push::WorkspacesReordered(_))
    })
}

fn leave_workspace(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    let joined = want!(
        w.me().directory(DirectoryCommand::AcceptInvite {
            code: theirs.code.clone()
        })?,
        DirectoryReply::Joined(x) => x
    );
    same!(joined.member_count, 2, "joined their team");
    let leave = || DirectoryCommand::LeaveWorkspace {
        workspace: theirs.workspace,
    };
    let left = want!(w.me().directory(leave())?, DirectoryReply::Left(l) => l);
    same!(
        (
            left.workspace,
            left.person,
            left.departure,
            left.reason.as_str(),
            left.member_count
        ),
        (theirs.workspace, me, Departure::Left, "", 1),
        "left"
    );
    // The person's other sessions hear it; this one has its answer.
    w.me()
        .expect_quiet("member_left", |p| matches!(p, Push::MemberLeft(_)))?;
    let again = want!(w.me().directory(leave())?, DirectoryReply::Left(l) => l);
    same!(again.member_count, 0, "gone already: nobody counted");
    let mine = create(w, "Studio", WorkspaceKind::Team)?;
    w.me().refused(
        DirectoryCommand::LeaveWorkspace { workspace: mine.id },
        ErrorCode::Forbidden,
        directory::OWNER_STAYS,
    )
}

fn kick_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, co) = with_member(w, WorkspaceKind::Team)?;
    let kick = |person, reason: &str| DirectoryCommand::KickMember {
        workspace: team.id,
        person,
        reason: reason.into(),
    };
    w.me()
        .refused(kick(me, ""), ErrorCode::Invalid, directory::KICK_YOURSELF)?;
    let left = want!(
        w.me().directory(kick(co.id, "  Spam  "))?,
        DirectoryReply::Left(l) => l
    );
    same!(
        (
            left.person,
            left.departure,
            left.reason.as_str(),
            left.member_count
        ),
        (co.id, Departure::Kicked, "Spam", 1),
        "kicked"
    );
    let again = want!(
        w.me().directory(kick(co.id, "Spam"))?,
        DirectoryReply::Left(l) => l
    );
    same!(
        (again.reason.as_str(), again.member_count),
        ("", 0),
        "not in it any more: nothing changes"
    );
    Ok(())
}

fn fetch_members(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, co) = with_member(w, WorkspaceKind::Team)?;
    let page = want!(
        w.me().directory(DirectoryCommand::FetchMembers(MemberQuery::everyone(team.id)))?,
        DirectoryReply::Members(p) => p
    );
    same!(page.total, 2, "everyone, counted");
    same!(
        sorted(page.members.iter().map(|m| m.person).collect()),
        sorted(vec![me, co.id]),
        "everyone"
    );
    let mut named = MemberQuery::everyone(team.id);
    named.query.clone_from(&co.find);
    let page = want!(
        w.me().directory(DirectoryCommand::FetchMembers(named))?,
        DirectoryReply::Members(p) => p
    );
    same!(
        page.members.iter().map(|m| m.person).collect::<Vec<_>>(),
        vec![co.id],
        "found by name ({})",
        co.find
    );
    let mut long = MemberQuery::everyone(team.id);
    long.query = "x".repeat(directory::MEMBER_QUERY_MAX + 1);
    w.me().refused(
        DirectoryCommand::FetchMembers(long),
        ErrorCode::Invalid,
        directory::QUERY_TOO_LONG,
    )
}

/// Only those who hold a capability (Transfer ownership's finder): the
/// owner; a capability the base role holds, everyone. Asked only by the
/// owner, moderators and role managers; an unknown name is refused.
fn fetch_members_holding(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, co) = with_member(w, WorkspaceKind::Team)?;
    let ask = |w: &mut dyn World, capability: &str| -> Result<Vec<_>, Failure> {
        let page = want!(
            w.me().directory(DirectoryCommand::FetchMembers(MemberQuery::holding(team.id, capability)))?,
            DirectoryReply::Members(p) => p
        );
        same!(
            page.total as usize,
            page.members.len(),
            "counted: {capability}"
        );
        Ok(sorted(page.members.iter().map(|m| m.person).collect()))
    };
    same!(ask(w, "manage_workspace")?, vec![me], "the owner");
    same!(
        ask(w, "manage_invites")?,
        sorted(vec![me, co.id]),
        "the base role's: everyone"
    );
    w.me().refused(
        DirectoryCommand::FetchMembers(MemberQuery::holding(team.id, "rule_everything")),
        ErrorCode::Invalid,
        directory::UNKNOWN_CAPABILITY,
    )?;
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        DirectoryCommand::FetchMembers(MemberQuery::holding(theirs.id, "manage_invites")),
        ErrorCode::Forbidden,
        directory::NO_CAPABILITY_FILTER,
    )
}
