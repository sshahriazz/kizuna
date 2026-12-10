//! Discover (C19, slice 4.8): the public communities on the mock server,
//! previewing and joining one without an invite, and a server admin
//! hiding one, as the server answers (the contract's rules and words).
//!
//! Listed: a public community the mock person is in, or one a test listed
//! ([`MockBackend::list_community`]), unless hidden. The mock person is a
//! server admin.

use kizuna_contract_directory::discover;

use super::MockBackend;
use super::directory::{invalid, structure_of};
use crate::backend::{
    ApiError, DirectoryReply, DiscoverListing, DiscoverQuery, ErrorCode, HiddenListing,
    MessageKind, Workspace, WorkspaceCategory, WorkspaceId, WorkspaceKind, WorkspacePreview,
    WorkspaceVisibility,
};
use crate::mock::ME_ID;

/// Communities the mock person isn't in, and those hidden from Discover.
#[derive(Debug, Clone, Default)]
pub(super) struct Listings {
    /// Others' communities, as their owners made them.
    others: Vec<Workspace>,
    /// Hidden, with when, the most recent last.
    hidden: Vec<(WorkspaceId, i64)>,
}

/// The server's `NOT_FOUND` for a community not listed (whatever the
/// reason, so a private one isn't revealed).
fn not_listed() -> ApiError {
    ApiError::new(ErrorCode::NotFound, discover::NOT_LISTED)
}

/// `w` as its Discover card shows it.
fn listing(w: &Workspace, joined: bool) -> DiscoverListing {
    DiscoverListing {
        id: w.id,
        name: w.name.clone(),
        description: w.about.description.clone(),
        icon_colour: w.about.icon_colour,
        member_count: w.member_count,
        created_at_ms: w.created_at_ms,
        joined,
        category: w.about.category,
        language: w.about.language.clone(),
    }
}

impl MockBackend {
    /// Tests: someone else's community, listed on Discover (it gets its
    /// kind's template as the server made it).
    pub fn list_community(&mut self, community: Workspace) {
        structure_of(&mut self.channels, &mut self.rng, &community);
        self.listings.others.push(community);
    }

    /// Every community (hidden or not) with whether the mock person is
    /// in it.
    fn communities(&self) -> impl Iterator<Item = (&Workspace, bool)> {
        self.workspaces
            .iter()
            .map(|w| (w, true))
            .chain(self.listings.others.iter().map(|w| (w, false)))
            .filter(|(w, _)| {
                w.kind == WorkspaceKind::Community && w.visibility == WorkspaceVisibility::Public
            })
    }

    /// Listed: a public community, not hidden.
    fn listed(&self) -> impl Iterator<Item = (&Workspace, bool)> {
        self.communities()
            .filter(|(w, _)| !self.listings.hidden.iter().any(|(id, _)| *id == w.id))
    }

    /// `directory.discover_workspaces`: matching the name or description,
    /// most members first.
    pub(super) fn discover(&self, asked: &DiscoverQuery) -> Result<DirectoryReply, ApiError> {
        let q = asked.query.trim().to_lowercase();
        if q.chars().count() > discover::DISCOVER_QUERY_MAX {
            return Err(invalid(discover::QUERY_TOO_LONG));
        }
        let mut found: Vec<DiscoverListing> = self
            .listed()
            .filter(|(w, _)| {
                q.is_empty()
                    || w.name.to_lowercase().contains(&q)
                    || w.about.description.to_lowercase().contains(&q)
            })
            .filter(|(w, _)| {
                asked.category == WorkspaceCategory::Unspecified
                    || w.about.category == asked.category
            })
            .filter(|(w, _)| asked.language.is_empty() || w.about.language == asked.language)
            .map(|(w, joined)| listing(w, joined))
            .collect();
        found.sort_by_key(|l| std::cmp::Reverse(l.member_count));
        let total = u32::try_from(found.len()).unwrap_or(u32::MAX);
        let listings = found
            .into_iter()
            .skip(usize::try_from(asked.offset).unwrap_or(usize::MAX))
            .take(usize::try_from(discover::page_size(asked.limit)).unwrap_or(usize::MAX))
            .collect();
        Ok(DirectoryReply::Discovered { listings, total })
    }

    /// `directory.preview_workspace`: a listed community's card and its
    /// channels' names.
    pub(super) fn preview(&mut self, workspace: WorkspaceId) -> Result<DirectoryReply, ApiError> {
        let (w, joined) = self
            .listed()
            .find(|(w, _)| w.id == workspace)
            .map(|(w, joined)| (w.clone(), joined))
            .ok_or_else(not_listed)?;
        let channel_names = structure_of(&mut self.channels, &mut self.rng, &w)
            .channels
            .iter()
            .map(|(c, _)| c.name.clone())
            .take(discover::PREVIEW_CHANNELS_MAX)
            .collect();
        Ok(DirectoryReply::Preview(WorkspacePreview {
            listing: listing(&w, joined),
            channel_names,
            rules_screening: false,
        }))
    }

    /// `directory.join_workspace`: as accepting an invite (in already is
    /// fine; #general hears "joined").
    pub(super) fn join(&mut self, workspace: WorkspaceId) -> Result<DirectoryReply, ApiError> {
        if let Some(w) = self.workspaces.iter().find(|w| w.id == workspace) {
            return Ok(DirectoryReply::Joined(w.clone()));
        }
        if !self.listed().any(|(w, _)| w.id == workspace) {
            return Err(not_listed());
        }
        let at = self
            .listings
            .others
            .iter()
            .position(|w| w.id == workspace)
            .ok_or_else(not_listed)?;
        let mut joined = self.listings.others.remove(at);
        joined.member_count += 1;
        joined.joined_at_ms = self.now_ms;
        self.workspaces.push(joined.clone());
        let general = structure_of(&mut self.channels, &mut self.rng, &joined).general();
        if let Some(general) = general {
            self.write(general.id, ME_ID, MessageKind::Joined);
        }
        Ok(DirectoryReply::Joined(joined))
    }

    /// `directory.set_discover_hidden` (a server admin: the mock person).
    pub(super) fn set_hidden(
        &mut self,
        workspace: WorkspaceId,
        hidden: bool,
    ) -> Result<DirectoryReply, ApiError> {
        if !self.communities().any(|(w, _)| w.id == workspace) {
            return Err(not_listed());
        }
        let was = self.listings.hidden.iter().any(|(id, _)| *id == workspace);
        if hidden && !was {
            self.listings.hidden.push((workspace, self.now_ms));
        } else if !hidden {
            self.listings.hidden.retain(|(id, _)| *id != workspace);
        }
        Ok(DirectoryReply::DiscoverHidden { workspace, hidden })
    }

    /// `directory.fetch_discover_hidden`: the most recently hidden first,
    /// after `before`.
    pub(super) fn hidden(&self, before: Option<(i64, WorkspaceId)>, limit: u32) -> DirectoryReply {
        let mut all: Vec<HiddenListing> = self
            .listings
            .hidden
            .iter()
            .filter_map(|(id, at)| {
                let (w, joined) = self.communities().find(|(w, _)| w.id == *id)?;
                Some(HiddenListing {
                    listing: listing(w, joined),
                    hidden_at_ms: *at,
                    hidden_by: Some(ME_ID),
                })
            })
            .filter(|h| before.is_none_or(|b| (h.hidden_at_ms, h.listing.id) < b))
            .collect();
        all.sort_by_key(|h| std::cmp::Reverse((h.hidden_at_ms, h.listing.id)));
        let size = usize::try_from(discover::hidden_page_size(limit)).unwrap_or(usize::MAX);
        let more = all.len() > size;
        all.truncate(size);
        DirectoryReply::Hidden {
            listings: all,
            more,
        }
    }
}
