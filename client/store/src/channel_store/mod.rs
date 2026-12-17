//! Each workspace's channels and categories (slice 5.1), as the server last
//! said, kept per workspace for the sidebar, the channel header and the
//! create dialog (the catalog's `workspace_channels`).
//!
//! - Nothing is fetched by itself: a screen asks for a workspace's
//!   channels (its caller's fetch) when it opens it. A fetch still on its
//!   way is superseded by a newer one (its answer is ignored).
//! - Every workspace asked for is fetched again whenever a signed-in
//!   connection opens, so it is fresh after a reconnect or a sign-in.
//! - A channel or category made here (the create reply) or by someone
//!   else (the `conversation.channel_created` and
//!   `conversation.category_created` pushes) joins its workspace's list
//!   at once, in the sidebar's order ([`WorkspaceChannels::sort`]); each
//!   appears once, however it arrives. One made while a fetch was on its
//!   way is kept when the (older) list arrives.
//! - The same holds for what changes a channel (C21): its settings and
//!   moves (`conversation.channel_updated`, or the answer to changing
//!   them), archiving (`conversation.channel_archived`), joining, leaving
//!   and hiding (`conversation.channel_member_added`,
//!   `conversation.channel_member_removed`, `conversation.channel_hidden`,
//!   or the answer) and its fetched details, which say how the person sees
//!   it now.
//! - Signing out or in forgets it all.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, Category, Channel, ChannelId, ChannelUpdate, CommandId, ConversationReply, Push,
    Reply, WorkspaceChannels, WorkspaceId,
};

/// One workspace's state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Entry {
    /// `None` until the server has answered a fetch.
    list: Option<WorkspaceChannels>,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
    /// Made while the fetch was on its way: applied again on its answer.
    since: Vec<Made>,
}

/// A change to a workspace's list, kept while a fetch is on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Made {
    /// Made, or changed as a whole.
    Channel(Channel),
    Category(Category),
    /// Its settings and the places a move shifted.
    Updated(ChannelUpdate),
    /// Archived.
    Gone(ChannelId),
    /// As the person sees it after joining, leaving or hiding it.
    Membership(Channel),
    /// As the person sees it now (its details): only if listed.
    Seen(Channel),
}

impl Entry {
    /// Applies `made` to the list (if loaded); true if it changed.
    fn apply(&mut self, made: &Made) -> bool {
        let Some(list) = &mut self.list else {
            return false;
        };
        match made {
            Made::Channel(c) => list.add_channel(c),
            Made::Category(c) => list.add_category(c),
            Made::Updated(u) => list.apply_update(u),
            Made::Gone(c) => list.remove_channel(*c),
            Made::Membership(c) => list.apply_membership(c),
            Made::Seen(c) => list.refresh_channel(c),
        }
    }
}

/// The channels store: per workspace (by id), its channels and categories
/// and whether they are loading or failed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channels {
    by_workspace: BTreeMap<WorkspaceId, Entry>,
}

impl Channels {
    /// `workspace`'s channels and categories, once the server has said.
    #[must_use]
    pub fn get(&self, workspace: WorkspaceId) -> Option<&WorkspaceChannels> {
        self.by_workspace.get(&workspace)?.list.as_ref()
    }

    /// The server has answered a fetch of `workspace` since signing in.
    #[must_use]
    pub fn loaded(&self, workspace: WorkspaceId) -> bool {
        self.get(workspace).is_some()
    }

    /// A fetch of `workspace` is on its way.
    #[must_use]
    pub fn fetching(&self, workspace: WorkspaceId) -> bool {
        self.by_workspace
            .get(&workspace)
            .is_some_and(|e| e.fetching.is_some())
    }

    /// Why the last fetch of `workspace` failed, if it did.
    #[must_use]
    pub fn error(&self, workspace: WorkspaceId) -> Option<&str> {
        self.by_workspace.get(&workspace)?.error.as_deref()
    }

    /// The workspaces asked for so far (fetched again on reconnecting).
    pub fn workspaces(&self) -> impl Iterator<Item = WorkspaceId> {
        self.by_workspace.keys().copied()
    }

    /// Fetch `id` asks for `workspace` (an older one is superseded).
    pub fn asked(&mut self, workspace: WorkspaceId, id: CommandId) {
        let entry = self.by_workspace.entry(workspace).or_default();
        entry.fetching = Some(id);
    }

    /// Forgets everything (signed out, or someone else signed in); the
    /// workspaces that had anything.
    pub fn clear(&mut self) -> Vec<WorkspaceId> {
        std::mem::take(&mut self.by_workspace).into_keys().collect()
    }

    /// `list` as an earlier run kept it (O5): shown until the server's
    /// list replaces it (the workspace is fetched again with the others on
    /// connecting). Only for a workspace nothing is known of yet; true if
    /// it changed.
    pub fn restore(&mut self, list: WorkspaceChannels) -> bool {
        let workspace = list.workspace_id;
        if self.by_workspace.contains_key(&workspace) {
            return false;
        }
        let entry = Entry {
            list: Some(list),
            ..Entry::default()
        };
        self.by_workspace.insert(workspace, entry);
        true
    }

    /// Forgets `workspace` (the person left it, or was removed): true if
    /// anything was known of it. A fetch of it on its way is dropped too.
    pub fn forget(&mut self, workspace: WorkspaceId) -> bool {
        self.by_workspace.remove(&workspace).is_some()
    }

    /// The server's answer to command `id`; the workspace it changed, if
    /// any.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<WorkspaceId> {
        if let Some((workspace, entry)) = self
            .by_workspace
            .iter_mut()
            .find(|(_, e)| e.fetching == Some(id))
        {
            entry.fetching = None;
            let since = std::mem::take(&mut entry.since);
            let changed = match result {
                Ok(Reply::Conversation(ConversationReply::Channels(list))) => {
                    let before = entry.list.replace(list.clone());
                    entry.error = None;
                    for made in &since {
                        entry.apply(made);
                    }
                    before != entry.list
                }
                Err(e) => {
                    entry.error = Some(e.message().to_owned());
                    true
                }
                Ok(_) => false,
            };
            return changed.then_some(*workspace);
        }
        let Ok(Reply::Conversation(reply)) = result else {
            return None;
        };
        match reply {
            ConversationReply::ChannelCreated(c) => {
                self.made(c.workspace_id, Made::Channel(c.clone()))
            }
            ConversationReply::CategoryCreated(c) => {
                self.made(c.workspace_id, Made::Category(c.clone()))
            }
            ConversationReply::ChannelUpdated(u) => {
                self.made(u.workspace, Made::Updated(u.clone()))
            }
            ConversationReply::ChannelArchived(g) => self.made(g.workspace, Made::Gone(g.channel)),
            ConversationReply::Membership(c) => {
                self.made(c.workspace_id, Made::Membership(c.clone()))
            }
            ConversationReply::Details(d) => {
                self.made(d.channel.workspace_id, Made::Seen(d.channel.clone()))
            }
            _ => None,
        }
    }

    /// Something the server pushed; the workspace it changed, if any.
    pub fn pushed(&mut self, push: &Push) -> Option<WorkspaceId> {
        match push {
            Push::ChannelCreated(c) => self.made(c.workspace_id, Made::Channel(c.clone())),
            Push::CategoryCreated(c) => self.made(c.workspace_id, Made::Category(c.clone())),
            Push::ChannelUpdated(u) => self.made(u.workspace, Made::Updated(u.clone())),
            Push::ChannelArchived(g) => self.made(g.workspace, Made::Gone(g.channel)),
            Push::ChannelJoined(c) | Push::ChannelLeft(c) | Push::ChannelHidden(c) => {
                self.made(c.workspace_id, Made::Membership(c.clone()))
            }
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::WorkspaceCreated(_)
            | Push::WorkspaceJoined(_)
            | Push::MessagePosted(..)
            | Push::LayoutUpdated(_)
            | Push::ProfileUpdated(_)
            | Push::PresenceChanged(_)
            | Push::WorkspaceUpdated(_)
            | Push::WorkspacesReordered(_)
            | Push::MemberLeft(_)
            | Push::InviteReceived(_)
            | Push::ChannelHeadAdvanced(_)
            | Push::DmUpdated(_)
            | Push::DmLeft { .. }
            | Push::ThreadFollowing(_)
            | Push::ForumPostCreated(_)
            | Push::ForumPostUpdated(_)
            | Push::ForumTagsUpdated(_)
            | Push::MessageEdited(_)
            | Push::MessageDeleted(_)
            | Push::ReactionAdded(_)
            | Push::ReactionRemoved(_)
            | Push::MessagePinned(_)
            | Push::MessageUnpinned(_)
            | Push::SavedUpdated(_)
            | Push::ScheduledUpdated(_)
            | Push::HeldMessageUpdated(_)
            | Push::ThreadStarted(_)
            | Push::ThreadUpdated(_)
            | Push::TypingStarted(_)
            | Push::DraftUpdated(_)
            | Push::LinkCardsUpdated(_)
            | Push::ReadState(_)
            | Push::Access(_)
            | Push::Compliance(_) => None,
        }
    }

    /// A change to `workspace`'s list (a channel or category made, a
    /// channel changed): applied to it (if loaded), and kept for a fetch on
    /// its way.
    fn made(&mut self, workspace: WorkspaceId, made: Made) -> Option<WorkspaceId> {
        let entry = self.by_workspace.get_mut(&workspace)?;
        let changed = entry.apply(&made);
        if entry.fetching.is_some() {
            entry.since.push(made);
        }
        changed.then_some(workspace)
    }
}

#[cfg(test)]
mod tests;
