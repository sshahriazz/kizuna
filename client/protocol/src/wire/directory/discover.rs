//! Discover on the wire (slice 4.8): the listed communities, a preview,
//! joining without an invite, and the server admin's hidden list.
//! `mod.rs` routes here; joining answers as accepting an invite does.

use kizuna_client_core::backend::{
    DirectoryReply, DiscoverListing, DiscoverQuery, HiddenListing, IdError, WorkspaceId,
    WorkspacePreview,
};
use kizuna_contract_directory::discover;
use kizuna_contract_envelope::Any;

use super::super::ids::{all, id, maybe_id, optional_id};
use super::super::{Fault, Request, decode};

pub(super) fn search(query: &DiscoverQuery) -> Request {
    Request::new(
        discover::DISCOVER_WORKSPACES,
        &discover::DiscoverWorkspaces {
            query: query.query.clone(),
            offset: query.offset,
            limit: query.limit,
            category: query.category.into(),
            language: query.language.clone(),
        },
    )
}

pub(super) fn preview(workspace: WorkspaceId) -> Request {
    Request::new(
        discover::PREVIEW_WORKSPACE,
        &discover::PreviewWorkspace {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn join(workspace: WorkspaceId) -> Request {
    Request::new(
        discover::JOIN_WORKSPACE,
        &discover::JoinWorkspace {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn set_hidden(workspace: WorkspaceId, hidden: bool) -> Request {
    Request::new(
        discover::SET_DISCOVER_HIDDEN,
        &discover::SetDiscoverHidden {
            workspace_id: workspace.to_wire(),
            hidden,
        },
    )
}

/// The hidden list after `before` (the last page's last), or from the
/// start.
pub(super) fn fetch_hidden(before: Option<(i64, WorkspaceId)>, limit: u32) -> Request {
    Request::new(
        discover::FETCH_DISCOVER_HIDDEN,
        &discover::FetchDiscoverHidden {
            before_ms: before.map_or(0, |(at, _)| at),
            before_id: optional_id(before.map(|(_, w)| w)),
            limit,
        },
    )
}

/// A page of listed communities.
pub(super) fn found(any: &Any) -> Result<DirectoryReply, Fault> {
    let page: discover::DiscoveredWorkspaces = decode(any, discover::DISCOVERED_WORKSPACES_TYPE)?;
    Ok(DirectoryReply::Discovered {
        listings: all(page.workspaces, listing)?,
        total: page.total,
    })
}

/// A listed community, as a stranger sees it (no listing: a fault).
pub(super) fn previewed(any: &Any) -> Result<DirectoryReply, Fault> {
    let preview: discover::WorkspacePreview = decode(any, discover::WORKSPACE_PREVIEW_TYPE)?;
    let shown = preview.workspace.ok_or(Fault::NotUnderstood)?;
    Ok(DirectoryReply::Preview(WorkspacePreview {
        listing: listing(shown)?,
        channel_names: preview.channel_names,
        rules_screening: preview.rules_screening,
    }))
}

/// A community hidden, or listed again.
pub(super) fn hidden_set(any: &Any) -> Result<DirectoryReply, Fault> {
    let set: discover::DiscoverHidden = decode(any, discover::DISCOVER_HIDDEN_TYPE)?;
    Ok(DirectoryReply::DiscoverHidden {
        workspace: id(&set.workspace_id)?,
        hidden: set.hidden,
    })
}

/// A page of the hidden list (an entry without its listing is skipped).
pub(super) fn hidden(any: &Any) -> Result<DirectoryReply, Fault> {
    let page: discover::HiddenWorkspaces = decode(any, discover::HIDDEN_WORKSPACES_TYPE)?;
    let mut listings = Vec::with_capacity(page.workspaces.len());
    for entry in page.workspaces {
        let Some(shown) = entry.workspace else {
            continue;
        };
        listings.push(HiddenListing {
            listing: listing(shown)?,
            hidden_at_ms: entry.hidden_at_ms,
            hidden_by: maybe_id(&entry.hidden_by)?,
        });
    }
    Ok(DirectoryReply::Hidden {
        listings,
        more: page.more,
    })
}

/// A listing as the app keeps it.
fn listing(d: discover::Discovered) -> Result<DiscoverListing, IdError> {
    Ok(DiscoverListing {
        id: id(&d.id)?,
        category: d.category(),
        icon_colour: d.icon_colour,
        member_count: d.member_count,
        created_at_ms: d.created_at_ms,
        joined: d.joined,
        name: d.name,
        description: d.description,
        language: d.language,
    })
}
