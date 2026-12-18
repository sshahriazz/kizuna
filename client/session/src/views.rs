//! What views ask: each method one [`Intent`] for the engine, answered at
//! once; what it changed reaches views as [`crate::SessionEvent`]s. Views
//! never send a command themselves: the engine builds them all.

use gpui::Context;
use kizuna_client_core::backend::{
    CategoryId, ChannelId, ChannelKind, CommandId, LayoutPatch, PersonId, PreferencesPatch,
    Refusal, RevokeTarget, Simulation, WorkspaceId, WorkspaceKind,
};
use kizuna_client_engine::{IdentityIntent, Intent, Outcome};
use kizuna_client_store::LocalId;

use crate::{Session, wall_clock_ms};

/// The command id an outcome carries, if one went.
fn sent(outcome: &Outcome) -> Option<CommandId> {
    match outcome {
        Outcome::Sent(id) => Some(*id),
        _ => None,
    }
}

fn changed(outcome: &Outcome) -> bool {
    *outcome != Outcome::Unchanged
}

impl Session {
    /// `channel` is open: it (and the [`crate::RECENT`] most recently
    /// opened) is subscribed to, so its messages arrive live, and its
    /// newest page loads (once: the window is kept while it stays recent).
    /// Call it whenever a channel shows; nothing is sent unless something
    /// changes.
    pub fn open_channel(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.handle(Intent::OpenChannel { channel }, cx);
    }

    /// Loads the page above `channel`'s window (scrolling up); false if
    /// there is nothing older or a page is already on its way.
    pub fn load_older(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::LoadOlder { channel }, cx))
    }

    /// Loads the page below `channel`'s window, when it doesn't reach the
    /// newest (scrolling down after scrolling far up).
    pub fn load_newer(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::LoadNewer { channel }, cx))
    }

    /// Back to `channel`'s newest messages: loads its newest page again
    /// when the window doesn't reach it (or its first page failed); false
    /// if it already does.
    pub fn jump_to_present(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::JumpToPresent { channel }, cx))
    }

    /// Sends `text` to `channel` of `workspace`: it shows at once among
    /// your messages on their way ([`crate::Messages::outgoing`]); its
    /// local id. What the server says comes later: the real message
    /// ([`crate::SessionEvent::Sent`]), or failed, with why.
    ///
    /// # Errors
    /// Why not ([`Refusal`]), sending nothing: the text breaks the body
    /// rule, the person can't post there (when the channel is known), or
    /// nobody is signed in (the message would have no author).
    pub fn send_message(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<LocalId, Refusal> {
        let intent = Intent::SendMessage {
            workspace,
            channel,
            text: text.to_owned(),
            written_at_ms: wall_clock_ms(),
        };
        match self.handle(intent, cx) {
            Outcome::Posted(local) => Ok(local),
            Outcome::Refused(why) => Err(why),
            // Never: a send is posted or refused.
            Outcome::Done | Outcome::Unchanged | Outcome::Sent(_) | Outcome::Attached(_) => {
                Err(Refusal::NotConnected)
            }
        }
    }

    /// Retry: your failed message `local` goes again, with the same
    /// idempotency key (a send that did reach the server comes back as
    /// that message, never twice); false if it isn't a failed one.
    pub fn retry_message(&mut self, local: LocalId, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::RetryMessage { local }, cx))
    }

    /// Deletes your failed message `local`, never sent; false if it isn't
    /// a failed one.
    pub fn discard_message(&mut self, local: LocalId, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::DiscardMessage { local }, cx))
    }

    /// Asks the server for `workspace`'s channels and categories (opening
    /// it, or Retry); the fetch's id. A fetch still on its way is
    /// superseded. The store has them when
    /// [`crate::SessionEvent::Channels`] names the workspace; it is fetched
    /// again whenever a signed-in connection opens.
    pub fn fetch_channels(
        &mut self,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        sent(&self.handle(Intent::FetchChannels { workspace }, cx))
    }

    /// Asks the server for the person's workspaces again (Retry).
    pub fn refresh_workspaces(&mut self, cx: &mut Context<Self>) {
        self.handle(Intent::RefreshWorkspaces, cx);
    }

    /// Asks for the person's sessions (Settings → Sessions, or Retry):
    /// [`Session::sessions`], again on every signed-in connection not
    /// resumed from now on.
    pub fn fetch_sessions(&mut self, cx: &mut Context<Self>) -> Option<CommandId> {
        sent(&self.handle(Intent::FetchSessions, cx))
    }

    /// Signs out `target` (never this device): off the list at once; its
    /// [`crate::SessionEvent::Reply`] says whether the server did. `None`:
    /// nothing on the list to sign out.
    pub fn revoke_sessions(
        &mut self,
        target: RevokeTarget,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        sent(&self.handle(Intent::RevokeSessions { target }, cx))
    }

    /// Changes the preferences: shown at once, then sent; `Ok(None)` if
    /// they were so already.
    ///
    /// # Errors
    /// The patch breaks a rule (the server's words): nothing changed.
    pub fn update_preferences(
        &mut self,
        patch: PreferencesPatch,
        cx: &mut Context<Self>,
    ) -> Result<Option<CommandId>, Refusal> {
        match self.handle(Intent::UpdatePreferences { patch }, cx) {
            Outcome::Refused(why) => Err(why),
            outcome => Ok(sent(&outcome)),
        }
    }

    /// Changes the panes' layout (the shell's sizes): applied at once, then
    /// sent; `Ok(None)` if it was so already, or the session keeps no
    /// layout (the sample).
    ///
    /// # Errors
    /// A width outside the contract's range: nothing changed.
    pub fn update_layout(
        &mut self,
        patch: LayoutPatch,
        cx: &mut Context<Self>,
    ) -> Result<Option<CommandId>, Refusal> {
        let intent = Intent::Identity(IdentityIntent::UpdateLayout { patch });
        match self.handle(intent, cx) {
            Outcome::Refused(why) => Err(why),
            outcome => Ok(sent(&outcome)),
        }
    }

    /// Asks the server to make a text channel `name` in `workspace`
    /// (`category`: a category's id, `None` uncategorised; `topic` may be
    /// empty). Check `name` with [`crate::channels::channel_name`] first.
    /// Its [`crate::SessionEvent::Reply`] carries the id returned
    /// ([`crate::ConversationReply::ChannelCreated`], or the server's
    /// refusal in words, such as [`crate::channels::channel_taken`]); the
    /// store has the channel then. While offline it waits
    /// ([`Session::is_waiting`]).
    pub fn create_channel(
        &mut self,
        workspace: WorkspaceId,
        name: impl Into<String>,
        category: Option<CategoryId>,
        topic: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::CreateChannel {
            workspace,
            name: name.into(),
            kind: ChannelKind::Text,
            category,
            topic: topic.into(),
            private: false,
            members: Vec::new(),
        };
        sent(&self.handle(intent, cx))
    }

    /// As [`Session::create_channel`], a private one: only its maker and
    /// `members` (members of the workspace) see and post in it.
    pub fn create_private_channel(
        &mut self,
        workspace: WorkspaceId,
        name: impl Into<String>,
        category: Option<CategoryId>,
        topic: impl Into<String>,
        members: Vec<PersonId>,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::CreateChannel {
            workspace,
            name: name.into(),
            kind: ChannelKind::Text,
            category,
            topic: topic.into(),
            private: true,
            members,
        };
        sent(&self.handle(intent, cx))
    }

    /// Asks the server to make a category `name` in `workspace` (Admins;
    /// check `name` with [`crate::channels::category_name`] first). Its
    /// [`crate::SessionEvent::Reply`] is
    /// [`crate::ConversationReply::CategoryCreated`] or the refusal; the
    /// store has it then.
    pub fn create_category(
        &mut self,
        workspace: WorkspaceId,
        name: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::CreateCategory {
            workspace,
            name: name.into(),
        };
        sent(&self.handle(intent, cx))
    }

    /// Asks the server to make a workspace; its
    /// [`crate::SessionEvent::Reply`] carries the id returned, and the list
    /// has it once made.
    pub fn create_workspace(
        &mut self,
        name: impl Into<String>,
        kind: WorkspaceKind,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::CreateWorkspace {
            name: name.into(),
            kind,
        };
        sent(&self.handle(intent, cx))
    }

    /// A new invite link to `workspace` (slice 4.2); its
    /// [`crate::SessionEvent::Reply`] is [`crate::DirectoryReply::Invite`].
    /// Pick `expires_in_s` and `max_uses` from
    /// [`crate::invites::EXPIRY_CHOICES`] and
    /// [`crate::invites::MAX_USES_CHOICES`], starting from
    /// [`crate::invite_defaults`]. While offline it waits
    /// ([`Session::is_waiting`]).
    pub fn create_invite(
        &mut self,
        workspace: WorkspaceId,
        expires_in_s: u32,
        max_uses: u32,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::CreateInvite {
            workspace,
            expires_in_s,
            max_uses,
        };
        sent(&self.handle(intent, cx))
    }

    /// The invites of `workspace` that still work, newest first
    /// ([`crate::DirectoryReply::Invites`]; managers only).
    pub fn fetch_invites(
        &mut self,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        sent(&self.handle(Intent::FetchInvites { workspace }, cx))
    }

    /// Stops invite `code` of `workspace` ([`crate::DirectoryReply::Invite`],
    /// revoked).
    pub fn revoke_invite(
        &mut self,
        workspace: WorkspaceId,
        code: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        let intent = Intent::RevokeInvite {
            workspace,
            code: code.into(),
        };
        sent(&self.handle(intent, cx))
    }

    /// Joins with invite `code` (a link or a code; signed in). Its
    /// [`crate::SessionEvent::Reply`] is [`crate::DirectoryReply::Joined`],
    /// and the list has the workspace then; in already answers the same
    /// way.
    pub fn accept_invite(
        &mut self,
        code: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Option<CommandId> {
        sent(&self.handle(Intent::AcceptInvite { code: code.into() }, cx))
    }

    /// Connect now instead of waiting for the next attempt (Retry; also
    /// after "Update required", to ask again).
    pub fn retry_now(&mut self, cx: &mut Context<Self>) {
        self.handle(Intent::RetryNow, cx);
    }

    /// Developer → Network: simulates `simulation` (false if the backend
    /// can't, a live one).
    pub fn simulate(&mut self, simulation: Simulation, cx: &mut Context<Self>) -> bool {
        changed(&self.handle(Intent::Simulate { simulation }, cx))
    }
}
