//! The invites to the person (slice 4.7): personal invites someone sent
//! them, newest first (the catalog's `Invite`, as the invitee sees it).
//!
//! - Fetched (`directory.fetch_my_invites`) when first asked for, and from
//!   then on every signed-in connection not resumed.
//! - One sent while connected arrives (`directory.invite_received`) and
//!   shows at once.
//! - Declining one answers with what is left (`directory.decline_invite`).
//! - Joining the workspace (here or on another device) drops its invites.
//! - Signing out or in forgets them.

use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, PersonalInvite, Push, Reply, WorkspaceId,
};

/// The invites store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Invitations {
    list: Vec<PersonalInvite>,
    loaded: bool,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
}

impl Invitations {
    /// The invites to the person that still work, newest first.
    #[must_use]
    pub fn list(&self) -> &[PersonalInvite] {
        &self.list
    }

    /// The server has answered a fetch since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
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

    /// Asked for since signing in: fetched again on reconnecting.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Fetch `id` went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId) -> bool {
        self.wanted = true;
        self.fetching.replace(id).is_none()
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        let fetch = self.fetching == Some(id);
        if fetch {
            self.fetching = None;
        }
        match result {
            // The fetch's answer, or what is left after declining one.
            Ok(Reply::Directory(DirectoryReply::MyInvites(now))) => {
                self.list.clone_from(now);
                if fetch {
                    self.loaded = true;
                    self.error = None;
                }
            }
            Ok(Reply::Directory(DirectoryReply::Joined(w))) => self.joined(w.id),
            Err(e) if fetch => self.error = Some(e.message().to_owned()),
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed; true if the list changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let before = self.list.len();
        match push {
            Push::InviteReceived(invite) => {
                self.list.retain(|have| have.code != invite.code);
                self.list.insert(0, invite.clone());
                return true;
            }
            Push::WorkspaceJoined(w) => self.joined(w.id),
            _ => {}
        }
        self.list.len() != before
    }

    /// In `workspace` now: its invites no longer show.
    fn joined(&mut self, workspace: WorkspaceId) {
        self.list.retain(|i| i.workspace != workspace);
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{
        ApiError, ErrorCode, Workspace, WorkspaceAbout, WorkspaceKind, WorkspaceVisibility,
    };

    use super::*;
    use crate::test_id as id;

    fn invite(code: &str, workspace: &str) -> PersonalInvite {
        PersonalInvite {
            code: code.into(),
            workspace: id(workspace),
            workspace_name: workspace.into(),
            kind: WorkspaceKind::Team,
            member_count: 3,
            icon_colour: None,
            invited_by: id("mei"),
            invited_by_name: "Mei Chen".into(),
            created_at_ms: 1,
            expires_at_ms: None,
        }
    }

    fn mine(list: Vec<PersonalInvite>) -> Result<Reply, BackendError> {
        Ok(Reply::Directory(DirectoryReply::MyInvites(list)))
    }

    fn garden() -> Workspace {
        Workspace {
            id: id("garden"),
            slug: "garden".into(),
            name: "Garden".into(),
            kind: WorkspaceKind::Team,
            owner_id: id("mei"),
            default_channel: None,
            member_count: 4,
            created_at_ms: 1,
            joined_at_ms: 2,
            visibility: WorkspaceVisibility::Private,
            about: WorkspaceAbout::default(),
        }
    }

    #[test]
    fn invites_are_fetched_pushed_declined_and_dropped_on_joining() {
        let mut i = Invitations::default();
        assert!(!i.wanted() && !i.loaded());
        assert!(i.asked(1));
        assert!(!i.asked(2), "loading shows already");
        assert!(i.wanted() && i.fetching());
        // The older fetch's answer: the list, but still loading.
        assert!(i.replied(1, &mine(vec![invite("A", "garden")])));
        assert!(i.fetching() && !i.loaded());
        assert!(i.replied(2, &mine(vec![invite("A", "garden")])));
        assert!(i.loaded() && !i.fetching());

        assert!(i.pushed(&Push::InviteReceived(invite("B", "attic"))));
        let codes = |i: &Invitations| i.list().iter().map(|x| x.code.clone()).collect::<Vec<_>>();
        assert_eq!(codes(&i), ["B", "A"]);
        // Declined: what's left.
        assert!(i.replied(3, &mine(vec![invite("A", "garden")])));
        assert_eq!(codes(&i), ["A"]);
        // Joined here, or elsewhere: its invites go.
        i.pushed(&Push::InviteReceived(invite("C", "attic")));
        assert!(i.replied(4, &Ok(Reply::Directory(DirectoryReply::Joined(garden())))));
        assert_eq!(codes(&i), ["C"]);
        assert!(i.pushed(&Push::WorkspaceJoined(Workspace {
            id: id("attic"),
            ..garden()
        })));
        assert!(i.list().is_empty());

        // A failed fetch keeps the list and says why.
        i.asked(5);
        assert!(i.replied(
            5,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ));
        assert_eq!(i.error(), Some("down"));
        assert!(!i.replied(6, &Ok(Reply::Pong)));
        i.clear();
        assert!(!i.wanted() && !i.loaded());
    }
}
