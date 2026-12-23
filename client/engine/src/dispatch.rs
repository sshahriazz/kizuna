//! [`Engine::handle`]: each [`Intent`] to the module that owns it.

use kizuna_client_core::backend::{Moment, SendOptions};

use crate::{Engine, Intent, Outcome, Topic, done, requests};

impl Engine {
    /// Does what `intent` asks, now; the answer at once. What it changed
    /// (topics, effects) comes with the next [`Engine::poll`]: call it
    /// after a batch of intents.
    pub fn handle(&mut self, intent: Intent, now: Moment) -> Outcome {
        match intent {
            Intent::OpenChannel { channel } => self.open_channel(channel, now),
            Intent::LoadOlder { channel } => done(self.messages.want_older(channel)),
            Intent::LoadNewer { channel } => done(self.messages.want_newer(channel)),
            Intent::JumpToPresent { channel } => done(self.messages.want_present(channel)),
            Intent::JumpToMessage { channel, message } => {
                done(self.messages.want_around(channel, message))
            }
            Intent::JumpToFirstUnread { channel } => {
                let first = self
                    .read_states()
                    .new_messages_marker(channel)
                    .map(|read| read.saturating_add(1));
                done(first.is_some_and(|seq| self.messages.want_around_seq(channel, seq)))
            }
            Intent::StopJumping { channel } => done(self.messages.stop_around(channel)),
            Intent::FetchMessage { channel, message } => {
                // Nobody to fetch for: the ask would be dropped, and marking its channel changed
                // would have its reader ask again, forever.
                done(self.signed_in_live() && self.messages.want_message(channel, message))
            }
            Intent::SendMessage {
                workspace,
                channel,
                text,
                written_at_ms,
            } => self.send_message(
                Some(workspace),
                channel,
                &text,
                SendOptions::default(),
                written_at_ms,
                now,
            ),
            Intent::RetryMessage { local } => self.retry_message(local, now),
            Intent::DiscardMessage { local } => done(self.messages.discard(local)),
            Intent::RememberSearch { words } => {
                // Nobody's are never kept: the next person would see them.
                let changed = self.me_id().is_some() && self.recent_searches.remember(&words);
                if changed {
                    self.topics.mark(Topic::RecentSearches);
                }
                done(changed)
            }
            Intent::FetchChannels { workspace } => self.fetch_channels(workspace, now),
            Intent::RefreshWorkspaces => self.refresh_workspaces(now),
            Intent::CreateChannel {
                workspace,
                name,
                kind,
                category,
                topic,
                private,
                members,
            } => self.ask(
                requests::create_channel(workspace, name, kind, category, topic, private, members),
                now,
            ),
            Intent::CreateCategory { workspace, name } => {
                self.ask(requests::create_category(workspace, name), now)
            }
            Intent::CreateWorkspace { name, kind } => {
                self.ask(requests::create_workspace(name, kind), now)
            }
            Intent::CreateInvite {
                workspace,
                expires_in_s,
                max_uses,
            } => self.ask(
                requests::create_invite(workspace, expires_in_s, max_uses),
                now,
            ),
            Intent::FetchInvites { workspace } => self.ask(requests::invites(workspace), now),
            Intent::RevokeInvite { workspace, code } => {
                self.ask(requests::revoke_invite(workspace, code), now)
            }
            Intent::AcceptInvite { code } => self.ask(requests::accept_invite(code), now),
            Intent::FetchSessions => self
                .fetch_sessions(now)
                .map_or(Outcome::Unchanged, Outcome::Sent),
            Intent::RevokeSessions { target } => self.revoke_sessions(target, now),
            Intent::UpdatePreferences { patch } => self.update_preferences(patch, now),
            Intent::Identity(intent) => self.identity(intent, now),
            Intent::Directory(intent) => self.directory(intent, now),
            Intent::Conversation(intent) => self.conversation(intent, now),
            Intent::Messaging(intent) => self.messaging(intent, now),
            Intent::ReadState(intent) => self.readstate(intent, now),
            Intent::Media(intent) => self.media(intent, now),
            Intent::Access(intent) => self.access_intent(intent, now),
            Intent::Compliance(intent) => self.compliance(intent, now),
            Intent::RetryNow => {
                self.suspended = false;
                self.backend.retry_now(now);
                Outcome::Done
            }
            Intent::Lifecycle(change) => self.lifecycle(change, now),
            Intent::Simulate { simulation } => self.simulate(simulation, now),
            Intent::SignedIn { account } => self.signed_in(account),
            Intent::PrincipalChanged { principal } => self.principal_changed(principal),
            Intent::SignOut => self.sign_out(),
        }
    }
}
