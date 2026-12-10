//! Each workspace's channels and categories (slice 5.1), as the server last
//! said, kept per workspace for the sidebar, the channel header and the
//! create dialog.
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
//! - Signing out or in forgets it all.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, Category, Channel, CommandId, ConversationReply, Push, Reply, WorkspaceChannels,
    WorkspaceId,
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum Made {
    Channel(Channel),
    Category(Category),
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
        match result {
            Ok(Reply::Conversation(ConversationReply::ChannelCreated(c))) => {
                self.made(c.workspace_id, Made::Channel(c.clone()))
            }
            Ok(Reply::Conversation(ConversationReply::CategoryCreated(c))) => {
                self.made(c.workspace_id, Made::Category(c.clone()))
            }
            _ => None,
        }
    }

    /// Something the server pushed; the workspace it changed, if any.
    pub fn pushed(&mut self, push: &Push) -> Option<WorkspaceId> {
        match push {
            Push::ChannelCreated(c) => self.made(c.workspace_id, Made::Channel(c.clone())),
            Push::CategoryCreated(c) => self.made(c.workspace_id, Made::Category(c.clone())),
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::WorkspaceCreated(_)
            | Push::WorkspaceJoined(_)
            | Push::MessagePosted(_)
            | Push::LayoutUpdated(_)
            | Push::ProfileUpdated(_)
            | Push::PresenceChanged(_)
            | Push::WorkspaceUpdated(_)
            | Push::WorkspacesReordered(_)
            | Push::MemberLeft(_)
            | Push::InviteReceived(_)
            | Push::ChannelHeadAdvanced(_) => None,
        }
    }

    /// A channel or category made in `workspace`: into its list (if
    /// loaded), and kept for a fetch on its way.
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
mod tests {
    use kizuna_client_core::backend::{ApiError, ChannelKind, ChannelList, ErrorCode};

    use super::*;
    use crate::test_id;

    /// The workspace.
    fn w() -> WorkspaceId {
        test_id("w")
    }

    fn category(id: &str, name: &str, position: i32) -> Category {
        Category {
            id: test_id(id),
            workspace_id: w(),
            name: name.into(),
            position,
        }
    }

    fn channel(id: &str, category: Option<&str>, position: i32) -> Channel {
        Channel {
            id: test_id(id),
            workspace_id: w(),
            kind: ChannelKind::Text,
            category_id: category.map(test_id),
            name: id.into(),
            topic: String::new(),
            position,
            member_count: 3,
            is_private: false,
            created_by: None,
            created_at_ms: 1,
            can_post: true,
        }
    }

    fn list(categories: Vec<Category>, channels: Vec<Channel>) -> WorkspaceChannels {
        let mut list = WorkspaceChannels {
            workspace_id: w(),
            categories,
            channels,
            channel_list: ChannelList::All,
            may_create_channels: true,
            may_create_categories: true,
        };
        list.sort();
        list
    }

    fn names(store: &Channels) -> Vec<&str> {
        store
            .get(w())
            .unwrap()
            .channels
            .iter()
            .map(|c| c.name.as_str())
            .collect()
    }

    #[test]
    fn the_list_is_the_server_s_and_each_channel_appears_once_in_order() {
        let mut s = Channels::default();
        assert!(!s.loaded(w()) && !s.fetching(w()), "nothing assumed");
        s.asked(w(), 1);
        assert!(s.fetching(w()));
        // Another command's answer isn't the list.
        assert_eq!(s.replied(9, &Ok(Reply::Pong)), None);
        let fetched = list(
            vec![
                category("info", "Information", 0),
                category("text", "Text", 1),
            ],
            vec![
                channel("general", Some("text"), 0),
                channel("rules", Some("info"), 0),
                channel("announcements", Some("info"), 1),
            ],
        );
        assert_eq!(
            s.replied(
                1,
                &Ok(Reply::Conversation(ConversationReply::Channels(fetched)))
            ),
            Some(w())
        );
        assert!(s.loaded(w()) && !s.fetching(w()));
        assert_eq!(names(&s), ["rules", "announcements", "general"]);

        // Made here, then pushed too: once, in its place.
        let faq = channel("faq", Some("info"), 2);
        assert_eq!(
            s.replied(
                2,
                &Ok(Reply::Conversation(ConversationReply::ChannelCreated(
                    faq.clone()
                )))
            ),
            Some(w())
        );
        assert_eq!(s.pushed(&Push::ChannelCreated(faq)), None);
        // Someone else's: uncategorised goes first.
        assert_eq!(
            s.pushed(&Push::ChannelCreated(channel("lobby", None, 0))),
            Some(w())
        );
        assert_eq!(
            names(&s),
            ["lobby", "rules", "announcements", "faq", "general"]
        );

        // A category first in order moves its channels up.
        assert_eq!(
            s.pushed(&Push::CategoryCreated(category("a", "Alpha", -1))),
            Some(w())
        );
        s.pushed(&Push::ChannelCreated(channel("alpha-1", Some("a"), 0)));
        assert_eq!(
            names(&s),
            [
                "lobby",
                "alpha-1",
                "rules",
                "announcements",
                "faq",
                "general"
            ]
        );
        let sections: Vec<Option<&str>> = s
            .get(w())
            .unwrap()
            .sections()
            .iter()
            .map(|(c, _)| c.map(|c| c.name.as_str()))
            .collect();
        assert_eq!(
            sections,
            [None, Some("Alpha"), Some("Information"), Some("Text")]
        );

        // Another workspace's, never fetched here: ignored.
        let elsewhere = Channel {
            workspace_id: test_id("other"),
            ..channel("x", None, 0)
        };
        assert_eq!(s.pushed(&Push::ChannelCreated(elsewhere)), None);
    }

    #[test]
    fn a_newer_fetch_supersedes_and_what_was_made_meanwhile_is_kept() {
        let mut s = Channels::default();
        s.asked(w(), 1);
        s.asked(w(), 2);
        // Made while the fetch was on its way.
        assert_eq!(
            s.pushed(&Push::ChannelCreated(channel("new", None, 5))),
            None,
            "nothing to show yet"
        );
        // The superseded answer is ignored.
        let old = list(Vec::new(), vec![channel("stale", None, 0)]);
        assert_eq!(
            s.replied(
                1,
                &Ok(Reply::Conversation(ConversationReply::Channels(old)))
            ),
            None
        );
        assert!(s.fetching(w()) && !s.loaded(w()));
        // The list was read before "new" committed: kept.
        let fresh = list(Vec::new(), vec![channel("general", None, 0)]);
        s.replied(
            2,
            &Ok(Reply::Conversation(ConversationReply::Channels(fresh))),
        );
        assert_eq!(names(&s), ["general", "new"]);

        // A failure keeps the list and says why.
        s.asked(w(), 3);
        assert_eq!(
            s.replied(
                3,
                &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
            ),
            Some(w())
        );
        assert_eq!(s.error(w()), Some("down"));
        assert_eq!(names(&s), ["general", "new"], "kept");
        s.asked(w(), 4);
        s.replied(
            4,
            &Ok(Reply::Conversation(ConversationReply::Channels(list(
                Vec::new(),
                Vec::new(),
            )))),
        );
        assert_eq!(s.error(w()), None);

        assert_eq!(s.workspaces().collect::<Vec<_>>(), [w()]);
        // Left: forgotten, and not fetched again on reconnecting.
        assert!(s.forget(w()));
        assert!(!s.forget(w()), "nothing left");
        assert!(!s.loaded(w()) && s.workspaces().next().is_none());
        s.asked(w(), 5);
        assert_eq!(s.clear(), [w()]);
        assert!(!s.loaded(w()) && s.workspaces().next().is_none());
    }
}
