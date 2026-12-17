//! The directory (C19): changing workspaces, the rail's order, leaving,
//! members and kicking, personal invites, and Discover. The intents, and
//! the steps they share with the backend's events.

use kizuna_client_core::backend::directory::limits;
use kizuna_client_core::backend::{
    ChannelId, CommandId, DiscoverQuery, MemberQuery, Moment, PersonId, Refusal, WorkspaceChange,
    WorkspaceId,
};

use crate::{Engine, Outcome, Topic, requests};

/// What the person (or the app) wants of the directory (C19). Each answer
/// that is the reply itself comes as its [`crate::Notice::Replied`]; the
/// stores keep what it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryIntent {
    /// Change `change.workspace`'s settings (its owner), checked by the
    /// contract's rules ([`Outcome::Refused`] if one breaks); the list has
    /// it once answered.
    UpdateWorkspace { change: WorkspaceChange },
    /// The owner hands `workspace` to `to`, a member.
    TransferOwnership {
        workspace: WorkspaceId,
        to: PersonId,
    },
    /// Move workspaces on the rail: those in `order` first, as named; the
    /// rest after. Shown at once, then sent; unchanged if so already.
    ReorderWorkspaces { order: Vec<WorkspaceId> },
    /// Leave `workspace` (not its owner); off the list, with its channels,
    /// once answered.
    LeaveWorkspace { workspace: WorkspaceId },
    /// Remove `person` from `workspace`, telling them `reason` (may be
    /// empty).
    KickMember {
        workspace: WorkspaceId,
        person: PersonId,
        reason: String,
    },
    /// A page of a workspace's members (the member list, slice 7.4).
    FetchMembers { query: MemberQuery },
    /// Invite `people` to `workspace`, each with a personal invite.
    InviteMembers {
        workspace: WorkspaceId,
        people: Vec<PersonId>,
    },
    /// The invites to the person; from then on fetched again on every
    /// signed-in connection.
    FetchMyInvites,
    /// Turn down invite `code`; the list is what is left once answered.
    DeclineInvite { code: String },
    /// The communities listed on Discover.
    DiscoverWorkspaces { query: DiscoverQuery },
    /// What a listed community shows a stranger.
    PreviewWorkspace { workspace: WorkspaceId },
    /// Join a listed community without an invite; the list has it once
    /// answered.
    JoinWorkspace { workspace: WorkspaceId },
    /// Hide a community from Discover, or list it again (a server admin).
    SetDiscoverHidden {
        workspace: WorkspaceId,
        hidden: bool,
    },
    /// The communities hidden from Discover, the most recently hidden
    /// first, after `before` (the last page's last).
    FetchDiscoverHidden {
        before: Option<(i64, WorkspaceId)>,
        limit: u32,
    },
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// [`crate::Intent::Directory`].
    pub(crate) fn directory(&mut self, intent: DirectoryIntent, now: Moment) -> Outcome {
        match intent {
            DirectoryIntent::UpdateWorkspace { change } => match change.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::update_workspace(change), now),
            },
            DirectoryIntent::TransferOwnership { workspace, to } => {
                self.ask(requests::transfer_ownership(workspace, to), now)
            }
            DirectoryIntent::ReorderWorkspaces { order } => self.reorder_workspaces(&order, now),
            DirectoryIntent::LeaveWorkspace { workspace } => {
                let id = self.send(requests::leave_workspace(workspace), now);
                self.workspaces.asked_leave(id);
                Outcome::Sent(id)
            }
            DirectoryIntent::KickMember {
                workspace,
                person,
                reason,
            } => {
                if reason.trim().chars().count() > limits::REASON_MAX {
                    return refused(limits::REASON_TOO_LONG);
                }
                self.ask(requests::kick_member(workspace, person, reason), now)
            }
            DirectoryIntent::FetchMembers { query } => {
                if query.query.trim().chars().count() > limits::MEMBER_QUERY_MAX {
                    return refused(limits::QUERY_TOO_LONG);
                }
                self.ask(requests::fetch_members(query), now)
            }
            DirectoryIntent::InviteMembers { workspace, people } => {
                if people.is_empty() || people.len() > limits::INVITE_MEMBERS_MAX {
                    return refused(limits::BAD_INVITEES);
                }
                self.ask(requests::invite_members(workspace, people), now)
            }
            DirectoryIntent::FetchMyInvites => Outcome::Sent(self.fetch_my_invites(now)),
            DirectoryIntent::DeclineInvite { code } => {
                self.ask(requests::decline_invite(code), now)
            }
            DirectoryIntent::DiscoverWorkspaces { query } => {
                if query.query.trim().chars().count() > limits::DISCOVER_QUERY_MAX {
                    return refused(limits::DISCOVER_QUERY_TOO_LONG);
                }
                self.ask(requests::discover(query), now)
            }
            DirectoryIntent::PreviewWorkspace { workspace } => {
                self.ask(requests::preview_workspace(workspace), now)
            }
            DirectoryIntent::JoinWorkspace { workspace } => {
                self.ask(requests::join_workspace(workspace), now)
            }
            DirectoryIntent::SetDiscoverHidden { workspace, hidden } => {
                self.ask(requests::set_discover_hidden(workspace, hidden), now)
            }
            DirectoryIntent::FetchDiscoverHidden { before, limit } => {
                self.ask(requests::discover_hidden(before, limit), now)
            }
        }
    }

    /// [`DirectoryIntent::ReorderWorkspaces`]: the rail as it shows now
    /// goes whole.
    fn reorder_workspaces(&mut self, order: &[WorkspaceId], now: Moment) -> Outcome {
        if !self.workspaces.reorder(order) {
            return Outcome::Unchanged;
        }
        self.topics.mark(Topic::Workspaces);
        let rail = self.workspaces.list().iter().map(|w| w.id).collect();
        let id = self.send(requests::reorder_workspaces(rail), now);
        self.workspaces.asked_reorder(id);
        Outcome::Sent(id)
    }

    /// Sends `directory.fetch_my_invites`; its id. From then on they are
    /// fetched again on every signed-in connection not resumed.
    pub(crate) fn fetch_my_invites(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::my_invites(), now);
        if self.invitations.asked(id) {
            self.topics.mark(Topic::Invitations);
        }
        id
    }

    /// The workspaces gone from the list: their channels, their windows
    /// (kept ones too, O5) and access are forgotten.
    pub(crate) fn forget_gone(&mut self, now: Moment) {
        for workspace in self.workspaces.take_gone() {
            let channels: Vec<ChannelId> = self
                .channels
                .get(workspace)
                .map(|list| list.channels.iter().map(|c| c.id).collect())
                .unwrap_or_default();
            self.forget_channels(&channels, now);
            if self.channels.forget(workspace) {
                self.topics.mark(Topic::Channels(workspace));
            }
            self.forget_access_of(workspace);
        }
    }
}
