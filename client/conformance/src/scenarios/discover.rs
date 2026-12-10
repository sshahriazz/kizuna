//! Discover's commands: finding listed communities, previewing and
//! joining one, and a server admin hiding one.

use kizuna_client_core::backend::{
    DirectoryCommand, DirectoryReply, DiscoverListing, DiscoverQuery, ErrorCode, WorkspaceId,
    WorkspaceKind,
};
use kizuna_contract_directory::discover;

use super::{create, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "discover_workspaces",
        covers: &[discover::DISCOVER_WORKSPACES],
        run: discover_workspaces,
    },
    Scenario {
        name: "preview_workspace",
        covers: &[discover::PREVIEW_WORKSPACE],
        run: preview_workspace,
    },
    Scenario {
        name: "join_workspace",
        covers: &[discover::JOIN_WORKSPACE],
        run: join_workspace,
    },
    Scenario {
        name: "set_discover_hidden",
        covers: &[discover::SET_DISCOVER_HIDDEN],
        run: set_discover_hidden,
    },
    Scenario {
        name: "fetch_discover_hidden",
        covers: &[discover::FETCH_DISCOVER_HIDDEN],
        run: fetch_discover_hidden,
    },
];

/// The listed communities matching `query`, and how many match in all.
fn search(w: &mut dyn World, query: &str) -> Result<(Vec<DiscoverListing>, u32), Failure> {
    let found = w
        .me()
        .directory(DirectoryCommand::DiscoverWorkspaces(DiscoverQuery {
            query: query.into(),
            ..DiscoverQuery::default()
        }))?;
    Ok(want!(
        found,
        DirectoryReply::Discovered { listings, total } => (listings, total)
    ))
}

/// Hides `workspace` from Discover, or lists it again.
fn hide(w: &mut dyn World, workspace: WorkspaceId, hidden: bool) -> Result<(), Failure> {
    let done = w
        .me()
        .directory(DirectoryCommand::SetDiscoverHidden { workspace, hidden })?;
    same!(
        done,
        DirectoryReply::DiscoverHidden { workspace, hidden },
        "hidden: {hidden}"
    );
    Ok(())
}

fn discover_workspaces(w: &mut dyn World) -> Result<(), Failure> {
    let listed = w.listed_community()?;
    let (found, total) = search(w, &listed.name)?;
    same!(
        (
            total,
            found.iter().map(|l| (l.id, l.joined)).collect::<Vec<_>>()
        ),
        (1, vec![(listed.workspace, false)]),
        "found by its name, {}",
        listed.name
    );
    // Not described and not a day old: not listed.
    create(w, "Fresh club", WorkspaceKind::Community)?;
    let (found, total) = search(w, "Fresh club")?;
    same!((found.len(), total), (0, 0), "a new community");
    let long = DiscoverQuery {
        query: "x".repeat(discover::DISCOVER_QUERY_MAX + 1),
        ..DiscoverQuery::default()
    };
    w.me().refused(
        DirectoryCommand::DiscoverWorkspaces(long),
        ErrorCode::Invalid,
        discover::QUERY_TOO_LONG,
    )
}

fn preview_workspace(w: &mut dyn World) -> Result<(), Failure> {
    let listed = w.listed_community()?;
    let preview = want!(
        w.me().directory(DirectoryCommand::PreviewWorkspace {
            workspace: listed.workspace
        })?,
        DirectoryReply::Preview(p) => p
    );
    same!(
        (
            preview.listing.id,
            preview.listing.name.as_str(),
            preview.listing.joined
        ),
        (listed.workspace, listed.name.as_str(), false),
        "its card"
    );
    // Its template's channels everyone sees (not #moderators), in order.
    same!(
        preview.channel_names,
        ["rules", "announcements", "general"],
        "its channels"
    );
    same!(preview.rules_screening, true, "newcomers screened");
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    w.me().refused(
        DirectoryCommand::PreviewWorkspace { workspace: team.id },
        ErrorCode::NotFound,
        discover::NOT_LISTED,
    )
}

fn join_workspace(w: &mut dyn World) -> Result<(), Failure> {
    let listed = w.listed_community()?;
    let join = |workspace| DirectoryCommand::JoinWorkspace { workspace };
    let joined = want!(
        w.me().directory(join(listed.workspace))?,
        DirectoryReply::Joined(x) => x
    );
    same!(
        (joined.id, joined.kind, joined.member_count),
        (listed.workspace, WorkspaceKind::Community, 2),
        "joined"
    );
    let again = want!(
        w.me().directory(join(listed.workspace))?,
        DirectoryReply::Joined(x) => x
    );
    same!(again.id, listed.workspace, "in already: joined");
    w.me()
        .refused(join(unknown()), ErrorCode::NotFound, discover::NOT_LISTED)
}

fn set_discover_hidden(w: &mut dyn World) -> Result<(), Failure> {
    let listed = w.listed_community()?;
    hide(w, listed.workspace, true)?;
    let (_, total) = search(w, &listed.name)?;
    same!(total, 0, "hidden: not found");
    hide(w, listed.workspace, false)?;
    let (_, total) = search(w, &listed.name)?;
    same!(total, 1, "listed again: found");
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    w.me().refused(
        DirectoryCommand::SetDiscoverHidden {
            workspace: team.id,
            hidden: true,
        },
        ErrorCode::NotFound,
        discover::NOT_LISTED,
    )
}

fn fetch_discover_hidden(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let listed = w.listed_community()?;
    hide(w, listed.workspace, true)?;
    let page = want!(
        w.me().directory(DirectoryCommand::FetchDiscoverHidden {
            before: None,
            limit: 0
        })?,
        DirectoryReply::Hidden { listings, .. } => listings
    );
    let first = page.first().ok_or_else(|| Failure::new("nothing hidden"))?;
    same!(
        (first.listing.id, first.hidden_by),
        (listed.workspace, Some(me)),
        "the most recently hidden first, by the person"
    );
    // Listed again, so a later run's Discover isn't short of it.
    hide(w, listed.workspace, false)
}
