//! Serving: each command answered (or refused) after the network's
//! delay, and the [`Backend`] calls that drive it.

use crate::time::Moment;

use super::directory::usable;
use super::{
    CONNECT, FLAKY_EVERY, InFlight, MockBackend, Network, RATE_LIMIT_FOR, RESTART_DOWN, Simulation,
};
use crate::backend::{
    ApiError, Backend, BackendError, Command, CommandId, ConversationCommand, ConversationReply,
    DirectoryCommand, DirectoryReply, ErrorCode, Event, IdempotencyKey, IdentityCommand,
    IdentityReply, Lifecycle, Push, Refusal, Reply, RevokeTarget, Status,
};

impl MockBackend {
    /// Sends `command` now: its answer comes after the network's delay.
    /// What it makes is stamped with the wall time at `now`.
    pub(super) fn dispatch(&mut self, id: CommandId, command: Command, now: Moment) {
        self.now_ms = self.clock.at(now);
        self.dispatched += 1;
        *self.arrivals.entry(id).or_default() += 1;
        let fails = self.network == Network::Flaky && self.dispatched.is_multiple_of(FLAKY_EVERY);
        // Sending is rate-limited, as the server's is; nothing else is.
        let limited = match &command {
            Command::Messaging(c) if super::answers::is_send(c) => self.sends.take(now).err(),
            Command::Messaging(_)
            | Command::Ping
            | Command::Identity(_)
            | Command::Directory(_)
            | Command::Conversation(_)
            | Command::ReadState(_)
            | Command::Media(_)
            | Command::Access(_)
            | Command::Audit(_)
            | Command::Compliance(_) => None,
        };
        let result = if let Some(retry_after) = limited {
            Err(ApiError::new(ErrorCode::RateLimited, "Slow down").with_retry_after(retry_after))
        } else if fails {
            Err(ApiError::new(
                ErrorCode::Unavailable,
                "The server couldn't take it just now.",
            ))
        } else {
            self.serve(id, &command)
        };
        // Every failure carries an id for support, as the server's do.
        let result = result
            .map_err(|e| BackendError::Api(e.with_error_id(format!("{:032x}", self.dispatched))));
        let due = now + self.network.rtt();
        for push in self.fresh.drain(..) {
            self.pushes.push((due, push));
        }
        self.in_flight.push(InFlight {
            id,
            command,
            due,
            result,
        });
    }

    /// The answer to `command`, from its context's server.
    fn serve(&mut self, id: CommandId, command: &Command) -> Result<Reply, ApiError> {
        match command {
            Command::Ping => Ok(Reply::Pong),
            Command::Identity(c) => self.serve_identity(c).map(Reply::Identity),
            Command::Directory(c) => self.serve_directory(c).map(Reply::Directory),
            Command::Conversation(c) => self.serve_conversation(c).map(Reply::Conversation),
            Command::Messaging(c) => self.serve_messaging(id, c).map(Reply::Messaging),
            Command::ReadState(c) => self.serve_readstate(c).map(Reply::ReadState),
            Command::Media(c) => self.serve_media(c).map(Reply::Media),
            Command::Access(c) => self.serve_access(c).map(Reply::Access),
            Command::Audit(c) => self.serve_audit(c).map(Reply::Audit),
            Command::Compliance(c) => self.serve_compliance(c).map(Reply::Compliance),
        }
    }

    fn serve_identity(&mut self, command: &IdentityCommand) -> Result<IdentityReply, ApiError> {
        match command {
            IdentityCommand::FetchSessions => Ok(IdentityReply::Sessions(self.sessions())),
            IdentityCommand::RevokeSessions(target) => {
                let gone: Vec<_> = self
                    .sessions()
                    .into_iter()
                    .filter(|s| !s.is_current)
                    .filter(|s| match target {
                        RevokeTarget::One(id) => s.id == *id,
                        RevokeTarget::AllOthers => true,
                    })
                    .map(|s| s.id)
                    .collect();
                let n = u32::try_from(gone.len()).unwrap_or(u32::MAX);
                // As the server: every session of the person's hears each
                // one end, this one too (C32).
                self.fresh
                    .extend(gone.iter().map(|id| Push::SessionRevoked { id: *id }));
                self.revoked.extend(gone);
                Ok(IdentityReply::SessionsRevoked(n))
            }
            IdentityCommand::FetchProfiles { ids } => self.fetch_profiles(ids),
            IdentityCommand::FetchPreferences => Ok(IdentityReply::Synced {
                preferences: self.preferences.clone(),
                layout: self.layout(),
            }),
            IdentityCommand::UpdatePreferences(patch) => {
                // As the server: a patch that changes nothing writes nothing.
                let changed = self
                    .preferences
                    .apply(patch)
                    .map_err(|why| ApiError::new(ErrorCode::Invalid, why))?;
                if changed {
                    self.preferences.0.version += 1;
                }
                Ok(IdentityReply::Preferences(self.preferences.clone()))
            }
            IdentityCommand::UpdateProfile(patch) => self.update_profile(patch),
            IdentityCommand::SetStatus(status) => self.set_custom_status(status),
            IdentityCommand::UpdateLayout(patch) => self.update_layout(patch),
            IdentityCommand::SetPresence(change) => self.set_presence(change),
            IdentityCommand::SubscribePresence { people } => self.subscribe_presence(people),
            IdentityCommand::SearchPeople {
                query,
                workspace,
                limit,
            } => self.search_people(query, *workspace, *limit),
        }
    }

    fn serve_directory(&mut self, command: &DirectoryCommand) -> Result<DirectoryReply, ApiError> {
        match command {
            DirectoryCommand::FetchMyWorkspaces => Ok(DirectoryReply::MyWorkspaces {
                workspaces: self.workspaces.clone(),
                policy: self.policy,
            }),
            DirectoryCommand::CreateWorkspace { name, kind } => self.create_workspace(name, *kind),
            DirectoryCommand::CreateInvite {
                workspace,
                expires_in_s,
                max_uses,
            } => self.create_invite(*workspace, *expires_in_s, *max_uses),
            DirectoryCommand::FetchInvites { workspace } => Ok(DirectoryReply::Invites(
                self.invites
                    .iter()
                    .rev()
                    .map(|(i, _)| i)
                    .filter(|i| i.workspace_id == *workspace && usable(i, self.now_ms).is_none())
                    .cloned()
                    .collect(),
            )),
            DirectoryCommand::RevokeInvite { workspace, code } => {
                self.revoke_invite(*workspace, code)
            }
            DirectoryCommand::AcceptInvite { code } => self.accept_invite(code),
            DirectoryCommand::UpdateWorkspace(change) => self.update_workspace(change),
            DirectoryCommand::TransferOwnership { workspace, to } => {
                self.transfer_ownership(*workspace, *to)
            }
            DirectoryCommand::ReorderWorkspaces { order } => self.reorder_workspaces(order),
            DirectoryCommand::LeaveWorkspace { workspace } => self.leave_workspace(*workspace),
            DirectoryCommand::KickMember {
                workspace,
                person,
                reason,
            } => self.kick_member(*workspace, *person, reason),
            DirectoryCommand::FetchMembers(query) => self.fetch_members(query),
            DirectoryCommand::InviteMembers { workspace, people } => {
                self.invite_members(*workspace, people)
            }
            DirectoryCommand::FetchMyInvites => Ok(self.my_invites()),
            DirectoryCommand::DeclineInvite { code } => self.decline_invite(code),
            DirectoryCommand::DiscoverWorkspaces(query) => self.discover(query),
            DirectoryCommand::PreviewWorkspace { workspace } => self.preview(*workspace),
            DirectoryCommand::JoinWorkspace { workspace } => self.join(*workspace),
            DirectoryCommand::SetDiscoverHidden { workspace, hidden } => {
                self.set_hidden(*workspace, *hidden)
            }
            DirectoryCommand::FetchDiscoverHidden { before, limit } => {
                Ok(self.hidden(*before, *limit))
            }
        }
    }

    fn serve_conversation(
        &mut self,
        command: &ConversationCommand,
    ) -> Result<ConversationReply, ApiError> {
        match command {
            ConversationCommand::FetchChannels { workspace } => self.fetch_channels(*workspace),
            ConversationCommand::CreateChannel {
                workspace,
                name,
                kind,
                category,
                private,
                topic,
                members,
            } => {
                let private = private.then_some(members.as_slice());
                self.create_channel(*workspace, name, *kind, *category, private, topic)
            }
            ConversationCommand::CreateCategory { workspace, name } => {
                self.create_category(*workspace, name)
            }
            ConversationCommand::UpdateChannel(change) => self.update_channel(change),
            ConversationCommand::ArchiveChannel { channel } => self.archive_channel(*channel),
            ConversationCommand::BrowseChannels { workspace, query } => {
                self.browse_channels(*workspace, query)
            }
            ConversationCommand::JoinChannel { channel } => {
                self.membership(*channel, Some(true), None)
            }
            ConversationCommand::LeaveChannel { channel } => {
                self.membership(*channel, Some(false), None)
            }
            ConversationCommand::HideChannel { channel, hidden } => {
                self.membership(*channel, None, Some(*hidden))
            }
            ConversationCommand::FetchChannelDetails { channel } => self.channel_details(*channel),
            ConversationCommand::FetchCommonChannels { workspace, person } => {
                self.common_channels(*workspace, *person)
            }
            ConversationCommand::SearchChannels {
                query,
                workspace,
                limit,
            } => self.search_channels(query, *workspace, *limit),
            ConversationCommand::OpenDm { people } => self.open_dm(people),
            ConversationCommand::FetchDms(query) => self.fetch_dms(query),
            ConversationCommand::AddToGroupDm { channel, people } => {
                self.add_to_group_dm(*channel, people)
            }
            ConversationCommand::RenameGroupDm { channel, name } => {
                self.rename_group_dm(*channel, name)
            }
            ConversationCommand::LeaveGroupDm { channel } => self.leave_group_dm(*channel),
            ConversationCommand::CreateThread { channel, message } => {
                self.create_thread(*channel, *message)
            }
            ConversationCommand::SetThreadFollowing { thread, following } => {
                self.set_following(*thread, *following)
            }
            ConversationCommand::FetchFollowedThreads(query) => Ok(self.followed_threads(query)),
            ConversationCommand::FetchThreads { threads } => self.threads_by_id(threads),
            ConversationCommand::FetchForumPosts(query) => self.forum_posts(query),
            ConversationCommand::SetForumTags { forum, tags } => self.set_forum_tags(*forum, tags),
            ConversationCommand::UpdateForumPost(change) => self.update_forum_post(change),
        }
    }
}

impl Backend for MockBackend {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        self.go(id, command, now);
        id
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        (id != 0 && id < self.next_id).then(|| super::sending::key_of(id))
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        if id == 0 || id >= self.next_id {
            self.events.push(Event::Reply(
                id,
                Err(BackendError::Refused(Refusal::NotResent)),
            ));
            return;
        }
        let on_its_way = self.in_flight.iter().any(|f| f.id == id)
            || self.outbox.iter().any(|(queued, _)| *queued == id);
        if !on_its_way {
            self.go(id, command, now);
        }
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        match self.status {
            Status::Connecting if self.connect_at.is_some_and(|at| at <= now) => {
                self.connect(now);
            }
            Status::Reconnecting { attempt, retry_at } if retry_at <= now => {
                // The wait is over: connecting, as the live connection
                // says, then up or waiting again.
                self.set_status(Status::Connecting);
                if self.down_until.is_some_and(|until| until > now) {
                    let attempt = attempt + 1;
                    self.set_status(Status::Reconnecting {
                        attempt,
                        retry_at: now + Self::backoff(attempt),
                    });
                } else {
                    self.connect(now);
                }
            }
            _ => {}
        }
        // Answers, in the order they arrive.
        self.in_flight.sort_by_key(|f| (f.due, f.id));
        let arrived = self.in_flight.iter().take_while(|f| f.due <= now).count();
        for f in self.in_flight.drain(..arrived) {
            self.events.push(Event::Reply(f.id, f.result));
        }
        // Then what they pushed, in order (kept for a resume while the
        // connection is down); a resume's replay ends right after the last
        // push kept for it.
        let delivers = self.delivers();
        // Nothing kept: it ends before anything live.
        self.replayed(0);
        let kept = self.replay_left();
        for (place, (at, push)) in std::mem::take(&mut self.pushes).into_iter().enumerate() {
            if delivers && at <= now {
                self.events.push(Event::Pushed(push));
                if place < kept {
                    self.replayed(1);
                }
            } else {
                self.pushes.push((at, push));
            }
        }
        std::mem::take(&mut self.events)
    }

    fn next_wake(&self) -> Option<Moment> {
        let held = !self.delivers();
        let mut next = self
            .in_flight
            .iter()
            .map(|f| f.due)
            .chain(self.pushes.iter().filter(|_| !held).map(|(at, _)| *at))
            .min();
        let mut consider = |at: Moment| next = Some(next.map_or(at, |n: Moment| n.min(at)));
        match self.status {
            Status::Connecting => {
                if let Some(at) = self.connect_at {
                    consider(at);
                }
            }
            Status::Reconnecting { retry_at, .. } => consider(retry_at),
            _ => {}
        }
        next
    }

    fn status(&self) -> Status {
        self.status
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        match simulation {
            Simulation::Network(Network::Offline) => {
                self.network = Network::Offline;
                self.connect_at = None;
                self.down_until = None;
                self.drop_in_flight(now);
                self.set_status(Status::Offline);
            }
            Simulation::Network(network) => {
                let was_offline = self.network == Network::Offline;
                self.network = network;
                if was_offline {
                    self.connect_at = Some(now + CONNECT);
                    self.set_status(Status::Connecting);
                } else if self.status.is_connected() {
                    self.set_status(Status::Connected { rtt: network.rtt() });
                }
            }
            Simulation::RateLimit => self.sends.exhaust(now, RATE_LIMIT_FOR),
            Simulation::RestartServer => {
                if self.network == Network::Offline {
                    return true;
                }
                self.down_until = Some(now + RESTART_DOWN);
                self.connect_at = None;
                self.drop_in_flight(now);
                // What it kept for a resume went with it.
                self.lose_session();
                self.set_status(Status::Reconnecting {
                    attempt: 1,
                    retry_at: now + Self::backoff(1),
                });
            }
        }
        true
    }

    fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        self.live_through(change, now);
    }
}
