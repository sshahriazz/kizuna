//! The person's workspaces on a live server (slice 4.1): one list the whole
//! app reads, as the server last said, never guessed.
//!
//! - Fetched (`directory.fetch_my_workspaces`) every time a signed-in
//!   connection opens, so it is fresh after a reconnect or a sign-in.
//! - A workspace made or joined here (the create or accept reply) or on
//!   another device (the `directory.workspace_created` and
//!   `directory.member_joined` pushes) joins it at once; each appears once,
//!   however it arrives.
//! - The policy (may this person create one?) is `None` until the server
//!   has said: screens wait for it rather than assume either answer. The
//!   server checks again on every create anyway.
//! - Signing out or in forgets it all.

use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Push, Reply, Workspace, WorkspaceId, WorkspacePolicy,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspaces {
    list: Vec<Workspace>,
    policy: Option<WorkspacePolicy>,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
}

impl Workspaces {
    /// Oldest membership first; workspaces made since at the end.
    #[must_use]
    pub fn list(&self) -> &[Workspace] {
        &self.list
    }

    /// One by id.
    #[must_use]
    pub fn get(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.list.iter().find(|w| w.id == id)
    }

    /// Who may create workspaces, once the server has said.
    #[must_use]
    pub fn policy(&self) -> Option<WorkspacePolicy> {
        self.policy
    }

    /// The server has answered at least once since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.policy.is_some()
    }

    /// Asked, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn asked(&mut self, id: CommandId) {
        self.fetching = Some(id);
    }

    /// Forgets everything (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adds `w` unless it is there already; true if it changed the list.
    fn add(&mut self, w: &Workspace) -> bool {
        match self.list.iter_mut().find(|have| have.id == w.id) {
            Some(have) if have == w => false,
            Some(have) => {
                have.clone_from(w);
                true
            }
            None => {
                self.list.push(w.clone());
                true
            }
        }
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.fetching == Some(id) {
            self.fetching = None;
            return match result {
                Ok(Reply::Directory(DirectoryReply::MyWorkspaces { workspaces, policy })) => {
                    // Made here while the list was on its way: keep them.
                    let made_since: Vec<Workspace> = self
                        .list
                        .iter()
                        .filter(|w| !workspaces.iter().any(|n| n.id == w.id))
                        .cloned()
                        .collect();
                    let before = (self.list.clone(), self.policy);
                    self.list.clone_from(workspaces);
                    for w in &made_since {
                        self.add(w);
                    }
                    self.policy = Some(*policy);
                    self.error = None;
                    before != (self.list.clone(), self.policy)
                }
                Ok(_) => false,
                Err(e) => {
                    self.error = Some(e.message().to_owned());
                    true
                }
            };
        }
        match result {
            Ok(Reply::Directory(
                DirectoryReply::WorkspaceCreated(w) | DirectoryReply::Joined(w),
            )) => self.add(w),
            _ => false,
        }
    }

    /// Something the server pushed; true if it changed the list.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            Push::WorkspaceCreated(w) | Push::WorkspaceJoined(w) => self.add(w),
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_)
            | Push::MessagePosted(_)
            | Push::ChannelHeadAdvanced(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{
        ApiError, ChannelRef, ErrorCode, WorkspaceKind, WorkspaceVisibility,
    };

    use super::*;
    use crate::test_id as id;

    fn ws(handle: &str, name: &str) -> Workspace {
        Workspace {
            id: id(handle),
            slug: name.to_lowercase(),
            name: name.into(),
            kind: WorkspaceKind::Team,
            owner_id: id("me"),
            default_channel: Some(ChannelRef {
                id: id(&format!("{handle}-general")),
                name: "general".into(),
            }),
            member_count: 1,
            created_at_ms: 1,
            joined_at_ms: 1,
            visibility: WorkspaceVisibility::Private,
        }
    }

    const ADMIN: WorkspacePolicy = WorkspacePolicy {
        admins_only: true,
        may_create: true,
    };

    #[test]
    fn the_list_is_the_server_s_and_each_workspace_appears_once() {
        let mut w = Workspaces::default();
        assert!(!w.loaded() && w.policy().is_none(), "nothing assumed");
        w.asked(1);
        assert!(w.fetching());
        // Another command's answer isn't the list.
        assert!(!w.replied(9, &Ok(Reply::Pong)));
        assert!(w.fetching());
        assert!(w.replied(
            1,
            &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
                workspaces: vec![ws("a", "Alpha")],
                policy: ADMIN,
            }))
        ));
        assert!(w.loaded() && !w.fetching());
        assert_eq!(w.policy(), Some(ADMIN));

        // Made here, then pushed again (another tab of the same server
        // racing): once.
        assert!(w.replied(
            2,
            &Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(ws(
                "b", "Beta"
            ))))
        ));
        assert!(!w.pushed(&Push::WorkspaceCreated(ws("b", "Beta"))));
        // Made on another device.
        assert!(w.pushed(&Push::WorkspaceCreated(ws("c", "Gamma"))));
        let names: Vec<&str> = w.list().iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Beta", "Gamma"]);
        assert_eq!(w.get(id("c")).map(|w| w.name.as_str()), Some("Gamma"));
    }

    #[test]
    fn a_workspace_joined_here_or_elsewhere_appears_once() {
        let mut w = Workspaces::default();
        w.asked(1);
        assert!(w.replied(
            2,
            &Ok(Reply::Directory(DirectoryReply::Joined(ws("j", "Joined"))))
        ));
        assert!(!w.pushed(&Push::WorkspaceJoined(ws("j", "Joined"))));
        assert!(w.pushed(&Push::WorkspaceJoined(ws("k", "Elsewhere"))));
        // The list was read before either join committed: both kept.
        w.replied(
            1,
            &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
                workspaces: vec![ws("old", "Old")],
                policy: ADMIN,
            })),
        );
        let ids: Vec<WorkspaceId> = w.list().iter().map(|w| w.id).collect();
        assert_eq!(ids, ["old", "j", "k"].map(id));
        // Joining again answers with it: nothing changes.
        assert!(!w.replied(
            3,
            &Ok(Reply::Directory(DirectoryReply::Joined(ws("j", "Joined"))))
        ));
    }

    #[test]
    fn a_fetch_keeps_what_was_made_meanwhile_and_failures_keep_the_list() {
        let mut w = Workspaces::default();
        w.asked(1);
        w.replied(
            2,
            &Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(ws(
                "new", "New",
            )))),
        );
        // The list was read before "New" committed.
        w.replied(
            1,
            &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
                workspaces: vec![ws("old", "Old")],
                policy: ADMIN,
            })),
        );
        let ids: Vec<WorkspaceId> = w.list().iter().map(|w| w.id).collect();
        assert_eq!(ids, ["old", "new"].map(id));

        w.asked(3);
        assert!(w.replied(
            3,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ));
        assert_eq!(w.error(), Some("down"));
        assert_eq!(w.list().len(), 2, "kept");
        assert_eq!(w.policy(), Some(ADMIN), "kept");

        w.clear();
        assert!(w.list().is_empty() && !w.loaded());
    }
}
