//! A simulated server (slice 1.11): answers every command after a delay,
//! and simulates the faults the Developer menu picks. Deterministic: it
//! uses no clock or randomness of its own, so the same calls at the same
//! times always give the same events.
//!
//! - **Network**
//!   - *Normal:* replies after [`BASE_RTT`].
//!   - *Offline:* no connection; commands wait in the outbox and go out,
//!     in order, once the network is back.
//!   - *High latency:* replies after [`HIGH_LATENCY`].
//!   - *Flaky:* every [`FLAKY_EVERY`]th command fails.
//! - **Restart server:** the connection drops. Reconnect attempts back off
//!   (1 s, 2 s, 4 s… up to 30 s) until the server is up again, after
//!   [`RESTART_DOWN`]. Commands in flight when it dropped are sent again
//!   (their ids are idempotency keys).
//! - **Rate limits:** like the server's `send` class (slice 2.3), posts
//!   past [`SEND_BURST`] at once, then [`SEND_PER_SECOND`], are refused
//!   with `RateLimited`. *Hit the rate limit* uses up the allowance for
//!   [`RATE_LIMIT_FOR`].
//! - **Sessions** (slice 3.3): the mock person's devices
//!   ([`crate::mock::device_sessions`]); revoking takes them off the list.
//!   Their "last active" times are counted back from the wall clock when
//!   the list is asked for (the one value here that reads a clock).
//! - **Workspaces, invites** (slices 4.1, 4.2): made, listed and joined as
//!   the server does.
//! - **Channels and categories** (slice 5.1): every workspace starts from
//!   its kind's template (a team #general and #random; a community the
//!   Information and Text channels categories). Its owner (the mock person,
//!   in what they made) is an Admin: may create channels and categories and
//!   post everywhere. Elsewhere they hold the base role: in a team they may
//!   create channels, in a community neither; #rules and #announcements
//!   are not theirs to post in. Names, kinds, privacy and categories are
//!   checked as the server checks them.
//! - **Messages** (slice 6.1): subscribing keeps the channels the mock
//!   person can see (refusing the rest, and more than
//!   [`messages::SUBSCRIBE_MAX`] at once). Sending checks the body and
//!   posting rights as the server does, counts against the posting
//!   allowance, gives each channel's messages their own sequence, and
//!   posts to the subscribers (this connection, when it subscribes: the
//!   sender's own sessions hear their messages too) with the channel's new
//!   head, after the reply. Sent again with the same id (on reconnect, or
//!   Retry: [`Backend::resend`], slice 6.3), it answers the same and posts
//!   nothing more; a refused send kept nothing, so sent again it posts.
//!   Joining by invite moves #general on (its "joined" message). Profiles
//!   are the mock people's ([`crate::mock::PEOPLE`]).
//! - **History** (slice 6.2): each channel keeps its messages; pages are
//!   read from the newest, before or after a seq, or around a seq or a
//!   message, at most [`messages::HISTORY_PAGE_MAX`] at once, as the
//!   server reads them. A channel the mock person can't see is refused.
//!   [`MockBackend::with_history`] starts every channel with that many
//!   messages by the mock people (tests and the frame bench).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kizuna_contract_conversation::{self as conversation, Posters};

use crate::backend::{
    Backend, BackendError, Category, Channel, ChannelHead, ChannelKind, ChannelList, ChannelRef,
    ChatMessage, Command, CommandId, Event, History, HistoryAnchor, Invite, MessageKind,
    NOT_RESENT, Profile, Push, Reply, RevokeTarget, Status, Workspace, WorkspaceChannels,
    WorkspaceKind, WorkspacePolicy, WorkspaceVisibility, messages, profiles,
};

/// Opening a connection takes this long.
pub const CONNECT: Duration = Duration::from_millis(300);
/// The round trip on a good network.
pub const BASE_RTT: Duration = Duration::from_millis(12);
/// The round trip on "High latency".
pub const HIGH_LATENCY: Duration = Duration::from_millis(1500);
/// On "Flaky", every this-many-th command fails.
pub const FLAKY_EVERY: u64 = 3;
/// A restarted server is down this long.
pub const RESTART_DOWN: Duration = Duration::from_millis(2500);
/// The longest wait between reconnect attempts.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// Posts allowed at once (the server's `send` class,
/// `apps/kizuna/src/gateway/limits.rs`)…
pub const SEND_BURST: u32 = 10;
/// …and per second after that.
pub const SEND_PER_SECOND: u32 = 5;
/// *Hit the rate limit* refuses posts this long.
pub const RATE_LIMIT_FOR: Duration = Duration::from_secs(5);

/// The network the mock simulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Network {
    #[default]
    Normal,
    Offline,
    HighLatency,
    Flaky,
}

impl Network {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Offline, Self::HighLatency, Self::Flaky];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Offline => "Offline",
            Self::HighLatency => "High latency",
            Self::Flaky => "Flaky (1 in 3 commands fail)",
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Offline => "offline",
            Self::HighLatency => "high-latency",
            Self::Flaky => "flaky",
        }
    }

    fn rtt(self) -> Duration {
        match self {
            Self::HighLatency => HIGH_LATENCY,
            _ => BASE_RTT,
        }
    }
}

/// A fault to simulate (Developer → Network).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Simulation {
    Network(Network),
    RestartServer,
    /// Use up the posting allowance (posts are refused for a while).
    RateLimit,
}

/// A token bucket on the mock's clock (GCRA: the theoretical arrival time),
/// so it stays deterministic.
#[derive(Debug, Default)]
struct Bucket {
    tat: Option<Instant>,
}

impl Bucket {
    const EVERY: Duration = Duration::from_millis(1000 / SEND_PER_SECOND as u64);

    fn tolerance() -> Duration {
        Self::EVERY * (SEND_BURST - 1)
    }

    /// Takes one at `now`; `Err(wait)` when over the limit.
    fn take(&mut self, now: Instant) -> Result<(), Duration> {
        let tat = self.tat.map_or(now, |t| t.max(now));
        let ahead = tat.saturating_duration_since(now);
        if ahead > Self::tolerance() {
            return Err(ahead - Self::tolerance());
        }
        self.tat = Some(tat + Self::EVERY);
        Ok(())
    }

    /// Full: nothing passes for `for_`.
    fn exhaust(&mut self, now: Instant, for_: Duration) {
        self.tat = Some(now + Self::tolerance() + for_);
    }
}

/// A command on its way: its answer arrives at `due`.
#[derive(Debug, Clone)]
struct InFlight {
    id: CommandId,
    command: Command,
    due: Instant,
    result: Result<Reply, BackendError>,
}

/// The simulated server. Starts connecting at `now` (see [`MockBackend::new`]).
#[derive(Debug)]
pub struct MockBackend {
    network: Network,
    status: Status,
    /// While connecting: when it is up.
    connect_at: Option<Instant>,
    /// After a restart: when the server is back.
    down_until: Option<Instant>,
    in_flight: Vec<InFlight>,
    outbox: VecDeque<(CommandId, Command)>,
    events: Vec<Event>,
    next_id: CommandId,
    /// Commands dispatched (Flaky fails every third).
    dispatched: u64,
    /// The last post's place, per server.
    seq: u64,
    /// Where each post went: sent again (its id is the idempotency key),
    /// it gets the same answer and isn't posted twice.
    posted: HashMap<CommandId, u64>,
    /// The posting allowance.
    sends: Bucket,
    /// Sessions signed out so far.
    revoked: HashSet<String>,
    /// Workspaces made so far.
    workspaces: Vec<Workspace>,
    /// Invites made (and test ones), each with its workspace.
    invites: Vec<(Invite, Workspace)>,
    /// Who may create them (the mock person is a server admin).
    policy: WorkspacePolicy,
    /// Each workspace's channels and categories (by workspace id), and who
    /// may post in each channel.
    channels: HashMap<String, Structure>,
    /// The channels this connection receives (slice 6.1).
    subscribed: Vec<String>,
    /// Each channel's messages, oldest first (by channel id): a message's
    /// seq is its place here, counting from 1.
    log: HashMap<String, Vec<ChatMessage>>,
    /// Messages each channel starts with ([`Self::with_history`]).
    history: u64,
    /// Each message sent, by its command id (the idempotency key): sent
    /// again, the same answer.
    sent: HashMap<CommandId, Reply>,
    /// What the command being answered pushes (moved to `pushes`).
    fresh: Vec<Push>,
    /// Pushes on their way, each arriving at its time (after its reply).
    pushes: Vec<(Instant, Push)>,
}

/// A workspace's channels and categories as the mock server keeps them.
#[derive(Debug, Clone)]
struct Structure {
    categories: Vec<Category>,
    /// With who may post in each, besides Admins.
    channels: Vec<(Channel, Posters)>,
}

impl MockBackend {
    /// A backend that starts connecting at `now` and is up [`CONNECT`] later.
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            network: Network::Normal,
            status: Status::Connecting,
            connect_at: Some(now + CONNECT),
            down_until: None,
            in_flight: Vec::new(),
            outbox: VecDeque::new(),
            events: Vec::new(),
            next_id: 1,
            dispatched: 0,
            seq: 1000,
            posted: HashMap::new(),
            sends: Bucket::default(),
            revoked: HashSet::new(),
            workspaces: Vec::new(),
            invites: Vec::new(),
            // The server's default: everyone signed in may create one.
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
            channels: HashMap::new(),
            subscribed: Vec::new(),
            log: HashMap::new(),
            history: 0,
            sent: HashMap::new(),
            fresh: Vec::new(),
            pushes: Vec::new(),
        }
    }

    /// From now on, who may create workspaces (tests of a server that
    /// says no).
    pub fn set_workspace_policy(&mut self, policy: WorkspacePolicy) {
        self.policy = policy;
    }

    /// Every channel starts with `n` messages by the mock people, a few
    /// minutes apart and ending just now (tests and the frame bench: a
    /// 100,000-message channel).
    #[must_use]
    pub fn with_history(mut self, n: u64) -> Self {
        self.set_history(n);
        self
    }

    /// As [`Self::with_history`], for channels not read yet.
    pub fn set_history(&mut self, n: u64) {
        self.history = n;
    }

    /// A backend already connected (tests that don't care about start-up).
    #[must_use]
    pub fn connected() -> Self {
        Self {
            status: Status::Connected { rtt: BASE_RTT },
            connect_at: None,
            ..Self::new(Instant::now())
        }
    }

    /// The network simulated now.
    #[must_use]
    pub fn network(&self) -> Network {
        self.network
    }

    /// Commands waiting in the outbox.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.outbox.len()
    }

    fn set_status(&mut self, status: Status) {
        if self.status != status {
            self.status = status;
            self.events.push(Event::Status(status));
        }
    }

    /// Sends `command` now: its answer comes after the network's delay.
    fn dispatch(&mut self, id: CommandId, command: Command, now: Instant) {
        self.dispatched += 1;
        let fails = self.network == Network::Flaky && self.dispatched.is_multiple_of(FLAKY_EVERY);
        let limited = match command {
            Command::Post { .. } | Command::SendMessage { .. } => self.sends.take(now).err(),
            Command::Ping
            | Command::FetchSessions
            | Command::RevokeSessions(_)
            | Command::FetchMyWorkspaces
            | Command::CreateWorkspace { .. }
            | Command::CreateInvite { .. }
            | Command::FetchInvites { .. }
            | Command::RevokeInvite { .. }
            | Command::AcceptInvite { .. }
            | Command::FetchChannels { .. }
            | Command::CreateChannel { .. }
            | Command::CreateCategory { .. }
            | Command::SubscribeChannels { .. }
            | Command::FetchProfiles { .. }
            | Command::FetchHistory { .. } => None,
        };
        let result = if let Some(retry_after) = limited {
            Err(BackendError::RateLimited { retry_after })
        } else if fails {
            Err(BackendError::Server(
                "The server couldn't take it just now.".into(),
            ))
        } else {
            match command {
                Command::Post { .. } => {
                    let seq = *self.posted.entry(id).or_insert_with(|| {
                        self.seq += 1;
                        self.seq
                    });
                    Ok(Reply::Posted { seq })
                }
                Command::Ping => Ok(Reply::Pong),
                Command::FetchSessions => Ok(Reply::Sessions(self.sessions())),
                Command::RevokeSessions(ref target) => {
                    let gone: Vec<String> = self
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
                    self.revoked.extend(gone);
                    Ok(Reply::SessionsRevoked(n))
                }
                Command::FetchMyWorkspaces => Ok(Reply::MyWorkspaces {
                    workspaces: self.workspaces.clone(),
                    policy: self.policy,
                }),
                Command::CreateWorkspace { ref name, kind } => self.create_workspace(name, kind),
                Command::CreateInvite {
                    ref workspace,
                    expires_in_s,
                    max_uses,
                } => self.create_invite(workspace, expires_in_s, max_uses),
                Command::FetchInvites { ref workspace } => Ok(Reply::Invites(
                    self.invites
                        .iter()
                        .rev()
                        .map(|(i, _)| i)
                        .filter(|i| i.workspace_id == *workspace && usable(i).is_none())
                        .cloned()
                        .collect(),
                )),
                Command::RevokeInvite {
                    ref workspace,
                    ref code,
                } => self.revoke_invite(workspace, code),
                Command::AcceptInvite { ref code } => self.accept_invite(code),
                Command::FetchChannels { ref workspace } => self.fetch_channels(workspace),
                Command::CreateChannel {
                    ref workspace,
                    ref name,
                    kind,
                    ref category,
                    private,
                    ref topic,
                } => {
                    self.create_channel(workspace, name, kind, category.as_deref(), private, topic)
                }
                Command::CreateCategory {
                    ref workspace,
                    ref name,
                } => self.create_category(workspace, name),
                Command::SubscribeChannels { ref channels } => self.subscribe(channels),
                Command::SendMessage {
                    ref channel,
                    ref text,
                } => self.send_message(id, channel, text),
                Command::FetchProfiles { ref ids } => fetch_profiles(ids),
                Command::FetchHistory {
                    ref channel,
                    ref anchor,
                    limit,
                } => self.fetch_history(channel, anchor, limit),
            }
        };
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

    /// A channel the mock person can see, with its workspace and whether
    /// they may post in it.
    fn visible(&self, channel: &str) -> Option<(&Workspace, &Channel, bool)> {
        self.workspaces.iter().find_map(|w| {
            let (c, posters) = self
                .channels
                .get(&w.id)?
                .channels
                .iter()
                .find(|(c, _)| c.id == channel)?;
            Some((w, c, is_admin(w) || *posters == Posters::Everyone))
        })
    }

    /// Receives `channels` from now on: those the mock person can see.
    fn subscribe(&mut self, channels: &[String]) -> Result<Reply, BackendError> {
        if channels.len() > messages::SUBSCRIBE_MAX {
            return Err(BackendError::Server(messages::TOO_MANY_CHANNELS.to_owned()));
        }
        let (seen, refused): (Vec<String>, Vec<String>) = channels
            .iter()
            .cloned()
            .partition(|c| self.visible(c).is_some());
        self.subscribed.clone_from(&seen);
        Ok(Reply::Subscribed {
            channels: seen,
            refused,
        })
    }

    /// Posts `text` in `channel` as the server would: once per command id,
    /// checked, sequenced, then pushed to the subscribers with the head.
    fn send_message(
        &mut self,
        id: CommandId,
        channel: &str,
        text: &str,
    ) -> Result<Reply, BackendError> {
        if let Some(reply) = self.sent.get(&id) {
            return Ok(reply.clone());
        }
        let refuse = |why: &str| Err(BackendError::Server(why.to_owned()));
        let Some((w, _, may_post)) = self.visible(channel) else {
            return refuse(messages::CANNOT_POST);
        };
        if !may_post {
            return refuse(messages::CANNOT_POST);
        }
        let workspace = w.id.clone();
        let text = messages::body(text).map_err(|why| BackendError::Server(why.to_owned()))?;
        let message = self.post(&workspace, channel, MessageKind::Text(text));
        let reply = Reply::MessageSent {
            id: message.id,
            seq: message.seq,
            created_at_ms: message.created_at_ms,
        };
        self.sent.insert(id, reply.clone());
        Ok(reply)
    }

    /// Writes a message by the mock person in `channel` of `workspace`:
    /// the next in the channel, pushed to the subscribers (if this
    /// connection is one) and the head to the members.
    fn post(&mut self, workspace: &str, channel: &str, kind: MessageKind) -> ChatMessage {
        let message = self.write(channel, crate::mock::ME, kind);
        if self.subscribed.iter().any(|c| c == channel) {
            self.fresh.push(Push::MessagePosted(message.clone()));
        }
        self.fresh.push(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: workspace.to_owned(),
            channel_id: channel.to_owned(),
            last_seq: message.seq,
            last_message_seq: message.seq,
            last_message_id: Some(message.id.clone()),
            last_message_at_ms: message.created_at_ms,
        }));
        message
    }

    /// `channel`'s messages, oldest first (made with its starting history
    /// the first time they're needed).
    fn log(&mut self, channel: &str) -> &mut Vec<ChatMessage> {
        let n = self.history;
        self.log
            .entry(channel.to_owned())
            .or_insert_with(|| seeded(channel, n, now_ms()))
    }

    /// Adds a message by `author` to `channel`'s, the next in order.
    fn write(&mut self, channel: &str, author: &str, kind: MessageKind) -> ChatMessage {
        let log = self.log(channel);
        let message = ChatMessage {
            channel_id: channel.to_owned(),
            id: mock_uuid(),
            seq: log.len() as u64 + 1,
            author_id: author.to_owned(),
            kind,
            created_at_ms: now_ms(),
        };
        log.push(message.clone());
        message
    }

    /// A page of `channel`'s messages, as the server reads them.
    fn fetch_history(
        &mut self,
        channel: &str,
        anchor: &HistoryAnchor,
        limit: u32,
    ) -> Result<Reply, BackendError> {
        if self.visible(channel).is_none() {
            return Err(BackendError::Server(messages::CANNOT_READ.to_owned()));
        }
        let max = messages::HISTORY_PAGE_MAX;
        let limit = if limit == 0 { max } else { limit.min(max) } as usize;
        let log = self.log(channel);
        let len = log.len();
        let index = |seq: u64| usize::try_from(seq).unwrap_or(usize::MAX).min(len);
        let around = |at: usize| {
            let end = (at.saturating_sub(limit / 2) + limit).min(len);
            (end.saturating_sub(limit), end)
        };
        let gone = || BackendError::Server(messages::NO_SUCH_MESSAGE.to_owned());
        // Indexes: seq n is at n - 1.
        let (lo, hi) = match anchor {
            HistoryAnchor::Latest => (len.saturating_sub(limit), len),
            HistoryAnchor::Before(seq) => {
                let end = index(seq.saturating_sub(1));
                (end.saturating_sub(limit), end)
            }
            HistoryAnchor::After(seq) => {
                let start = index(*seq);
                (start, (start + limit).min(len))
            }
            HistoryAnchor::AroundSeq(seq) => {
                if *seq == 0 || index(*seq) < usize::try_from(*seq).unwrap_or(usize::MAX) {
                    return Err(gone());
                }
                around(index(*seq) - 1)
            }
            HistoryAnchor::AroundId(id) => {
                around(log.iter().position(|m| m.id == *id).ok_or_else(gone)?)
            }
        };
        Ok(Reply::History(History {
            messages: log[lo..hi].to_vec(),
            more_before: lo > 0,
            more_after: hi < len,
            last_seq: len as u64,
        }))
    }

    /// A workspace made as the server would: the name checked the same
    /// way, owned by the mock person, with #general.
    fn create_workspace(&mut self, name: &str, kind: WorkspaceKind) -> Result<Reply, BackendError> {
        if !self.policy.may_create {
            return Err(BackendError::Server(
                kizuna_contract_directory::ADMINS_ONLY.to_owned(),
            ));
        }
        let name = kizuna_contract_directory::workspace_name(name)
            .map_err(|why| BackendError::Server(why.to_owned()))?;
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        let base =
            kizuna_contract_directory::slug_base(&name).unwrap_or_else(|| "workspace".into());
        let taken = |slug: &str| self.workspaces.iter().any(|w| w.slug == slug);
        let slug = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|s| !taken(s))
            .unwrap_or(base);
        let mut made = Workspace {
            id: mock_uuid(),
            slug,
            name,
            kind,
            owner_id: crate::mock::ME.to_owned(),
            default_channel: None,
            member_count: 1,
            created_at_ms: now_ms,
            joined_at_ms: now_ms,
            visibility: WorkspaceVisibility::default_for(kind),
        };
        let structure = Structure::template(&made);
        made.default_channel = structure.general();
        self.channels.insert(made.id.clone(), structure);
        self.workspaces.push(made.clone());
        Ok(Reply::WorkspaceCreated(made))
    }

    /// The workspace the mock person is in, or the server's refusal.
    fn member_of(&self, workspace: &str) -> Result<&Workspace, BackendError> {
        self.workspaces
            .iter()
            .find(|w| w.id == workspace)
            .ok_or_else(|| BackendError::Server(conversation::NOT_A_MEMBER.to_owned()))
    }

    /// The structure of `w`, made from its template the first time.
    fn structure(&mut self, w: &Workspace) -> &mut Structure {
        self.channels
            .entry(w.id.clone())
            .or_insert_with(|| Structure::template(w))
    }

    /// What the mock person sees of `workspace` (a member).
    fn fetch_channels(&mut self, workspace: &str) -> Result<Reply, BackendError> {
        let w = self.member_of(workspace)?.clone();
        let admin = is_admin(&w);
        let structure = self.structure(&w);
        let mut list = WorkspaceChannels {
            workspace_id: w.id.clone(),
            categories: structure.categories.clone(),
            channels: structure
                .channels
                .iter()
                .map(|(c, posters)| Channel {
                    member_count: w.member_count,
                    can_post: admin || *posters == Posters::Everyone,
                    ..c.clone()
                })
                .collect(),
            channel_list: ChannelList::default_for(w.kind),
            may_create_channels: may_create_channels(&w),
            may_create_categories: admin,
        };
        list.sort();
        Ok(Reply::Channels(list))
    }

    /// A text channel made as the server makes one, at the end of its
    /// category.
    fn create_channel(
        &mut self,
        workspace: &str,
        name: &str,
        kind: ChannelKind,
        category: Option<&str>,
        private: bool,
        topic: &str,
    ) -> Result<Reply, BackendError> {
        let refuse = |why: &str| Err(BackendError::Server(why.to_owned()));
        let w = self.member_of(workspace)?.clone();
        if !may_create_channels(&w) {
            return refuse(conversation::NO_CHANNELS);
        }
        if !kind.is_offered() {
            return refuse(conversation::KIND_NOT_YET);
        }
        if private {
            return refuse(conversation::NO_PRIVATE_YET);
        }
        let name =
            conversation::channel_name(name).map_err(|why| BackendError::Server(why.to_owned()))?;
        if topic.chars().count() > conversation::TOPIC_MAX {
            return refuse(crate::backend::channels::TOPIC_TOO_LONG);
        }
        let structure = self.structure(&w);
        let category = category.filter(|c| !c.is_empty());
        if let Some(id) = category
            && !structure.categories.iter().any(|c| c.id == id)
        {
            return refuse(crate::backend::channels::NO_SUCH_CATEGORY);
        }
        if structure.channels.iter().any(|(c, _)| c.name == name) {
            return refuse(&conversation::channel_taken(&name));
        }
        let position = structure
            .channels
            .iter()
            .filter(|(c, _)| c.category_id.as_deref() == category)
            .map(|(c, _)| c.position + 1)
            .max()
            .unwrap_or(0);
        let made = Channel {
            id: mock_uuid(),
            workspace_id: w.id.clone(),
            kind,
            category_id: category.map(str::to_owned),
            name,
            topic: topic.trim().to_owned(),
            position,
            member_count: w.member_count,
            is_private: false,
            created_by: Some(crate::mock::ME.to_owned()),
            created_at_ms: now_ms(),
            can_post: true,
        };
        structure.channels.push((made.clone(), Posters::Everyone));
        Ok(Reply::ChannelCreated(made))
    }

    /// A category made as the server makes one (Admins), last.
    fn create_category(&mut self, workspace: &str, name: &str) -> Result<Reply, BackendError> {
        let w = self.member_of(workspace)?.clone();
        if !is_admin(&w) {
            return Err(BackendError::Server(conversation::NO_CATEGORIES.to_owned()));
        }
        let name = conversation::category_name(name)
            .map_err(|why| BackendError::Server(why.to_owned()))?;
        let structure = self.structure(&w);
        let folded = name.to_lowercase();
        if let Some(have) = structure
            .categories
            .iter()
            .find(|c| c.name.to_lowercase() == folded)
        {
            return Err(BackendError::Server(conversation::category_taken(
                &have.name,
            )));
        }
        let made = Category {
            id: mock_uuid(),
            workspace_id: w.id.clone(),
            name,
            position: structure
                .categories
                .iter()
                .map(|c| c.position + 1)
                .max()
                .unwrap_or(0),
        };
        structure.categories.push(made.clone());
        Ok(Reply::CategoryCreated(made))
    }

    /// An invite to one of the mock person's workspaces, as the server
    /// makes one (only the offered choices).
    fn create_invite(
        &mut self,
        workspace: &str,
        expires_in_s: u32,
        max_uses: u32,
    ) -> Result<Reply, BackendError> {
        use kizuna_contract_directory::invites::{EXPIRY_CHOICES, MAX_USES_CHOICES, code_from};
        let Some(w) = self.workspaces.iter().find(|w| w.id == workspace).cloned() else {
            return Err(BackendError::Server(
                kizuna_contract_directory::NO_INVITES.to_owned(),
            ));
        };
        if !EXPIRY_CHOICES.contains(&expires_in_s) || !MAX_USES_CHOICES.contains(&max_uses) {
            return Err(BackendError::Server(
                "Choose how long the invite lasts and how many can use it from the lists.".into(),
            ));
        }
        let now = now_ms();
        let made = Invite {
            code: code_from(fastrand::u64(..).to_le_bytes()),
            workspace_id: w.id.clone(),
            created_by: crate::mock::ME.to_owned(),
            created_by_name: crate::mock::person_by_id(crate::mock::ME).name.to_owned(),
            uses: 0,
            max_uses: (max_uses > 0).then_some(max_uses),
            expires_at_ms: (expires_in_s > 0).then(|| now + i64::from(expires_in_s) * 1000),
            created_at_ms: now,
            revoked: false,
        };
        self.invites.push((made.clone(), w));
        Ok(Reply::Invite(made))
    }

    fn revoke_invite(&mut self, workspace: &str, code: &str) -> Result<Reply, BackendError> {
        let code = canonical(code)?;
        let (i, _) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code && i.workspace_id == workspace)
            .ok_or_else(|| {
                BackendError::Server(kizuna_contract_directory::invites::UNKNOWN.to_owned())
            })?;
        i.revoked = true;
        Ok(Reply::Invite(i.clone()))
    }

    /// Joins as the server does: in already is fine; otherwise the invite
    /// must still work, and its use is counted.
    fn accept_invite(&mut self, code: &str) -> Result<Reply, BackendError> {
        let code = canonical(code)?;
        let (invite, workspace) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code)
            .ok_or_else(|| {
                BackendError::Server(kizuna_contract_directory::invites::UNKNOWN.to_owned())
            })?;
        if let Some(w) = self.workspaces.iter().find(|w| w.id == workspace.id) {
            return Ok(Reply::Joined(w.clone()));
        }
        if let Some(problem) = usable(invite) {
            return Err(BackendError::Server(
                problem.message(&invite.created_by_name),
            ));
        }
        invite.uses += 1;
        workspace.member_count += 1;
        let mut joined = workspace.clone();
        joined.joined_at_ms = now_ms();
        self.workspaces.push(joined.clone());
        // The server writes "joined #general": that channel moves on. The
        // joiner subscribes to it only once it shows, so hears nothing.
        let general = self.structure(&joined).general();
        if let Some(general) = general {
            self.write(&general.id, crate::mock::ME, MessageKind::Joined);
        }
        Ok(Reply::Joined(joined))
    }

    /// Tests: an invite to someone else's `workspace` (one the mock person
    /// isn't in), so joining can be tried.
    /// It gets its kind's template (keeping its #general's id, if it has
    /// one), as the server made it.
    pub fn add_invite_to(&mut self, workspace: Workspace, invite: Invite) {
        self.structure(&workspace);
        self.invites.push((invite, workspace));
    }

    /// The mock person's sessions still signed in.
    fn sessions(&self) -> Vec<crate::backend::DeviceSession> {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        crate::mock::device_sessions(now_ms)
            .into_iter()
            .filter(|s| !self.revoked.contains(&s.id))
            .collect()
    }

    /// Up: everything in the outbox goes out, oldest first.
    fn connect(&mut self, now: Instant) {
        self.connect_at = None;
        self.down_until = None;
        self.set_status(Status::Connected {
            rtt: self.network.rtt(),
        });
        while let Some((id, command)) = self.outbox.pop_front() {
            self.dispatch(id, command, now);
        }
    }

    /// Command `id` goes now, or waits in the outbox while not connected.
    fn go(&mut self, id: CommandId, command: Command, now: Instant) {
        if self.status.is_connected() {
            self.dispatch(id, command, now);
        } else {
            self.outbox.push_back((id, command));
            self.events.push(Event::Queued(id));
        }
    }

    /// The connection dropped: what was in flight goes back to the outbox
    /// (in order), to be sent again.
    fn drop_in_flight(&mut self) {
        // What was being pushed is lost with the connection.
        self.pushes.clear();
        self.in_flight.sort_by_key(|f| f.id);
        for f in self.in_flight.drain(..).rev() {
            self.outbox.push_front((f.id, f.command));
        }
    }

    fn backoff(attempt: u32) -> Duration {
        let secs = 1u64 << attempt.saturating_sub(1).min(5);
        Duration::from_secs(secs).min(BACKOFF_MAX)
    }
}

impl Backend for MockBackend {
    fn send(&mut self, command: Command, now: Instant) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        self.go(id, command, now);
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Instant) {
        if id == 0 || id >= self.next_id {
            self.events.push(Event::Reply(
                id,
                Err(BackendError::Server(NOT_RESENT.to_owned())),
            ));
            return;
        }
        let on_its_way = self.in_flight.iter().any(|f| f.id == id)
            || self.outbox.iter().any(|(queued, _)| *queued == id);
        if !on_its_way {
            self.go(id, command, now);
        }
    }

    fn poll(&mut self, now: Instant) -> Vec<Event> {
        match self.status {
            Status::Connecting if self.connect_at.is_some_and(|at| at <= now) => {
                self.connect(now);
            }
            Status::Reconnecting { attempt, retry_at } if retry_at <= now => {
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
        // Then what they pushed, in order.
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pushes)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.pushes = later;
        self.events
            .extend(due.into_iter().map(|(_, push)| Event::Pushed(push)));
        std::mem::take(&mut self.events)
    }

    fn next_wake(&self) -> Option<Instant> {
        let mut next = self
            .in_flight
            .iter()
            .map(|f| f.due)
            .chain(self.pushes.iter().map(|(at, _)| *at))
            .min();
        let mut consider = |at: Instant| next = Some(next.map_or(at, |n: Instant| n.min(at)));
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

    fn simulate(&mut self, simulation: Simulation, now: Instant) -> bool {
        match simulation {
            Simulation::Network(Network::Offline) => {
                self.network = Network::Offline;
                self.connect_at = None;
                self.down_until = None;
                self.drop_in_flight();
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
                self.drop_in_flight();
                self.set_status(Status::Reconnecting {
                    attempt: 1,
                    retry_at: now + Self::backoff(1),
                });
            }
        }
        true
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The mock people asked for (each once; unknown ids left out), as the
/// server answers `identity.fetch_profiles`.
fn fetch_profiles(ids: &[String]) -> Result<Reply, BackendError> {
    if ids.len() > profiles::PROFILES_MAX {
        return Err(BackendError::Server(profiles::TOO_MANY_PROFILES.to_owned()));
    }
    let mut out: Vec<Profile> = Vec::new();
    for id in ids {
        if out.iter().any(|p| p.id == *id) {
            continue;
        }
        if let Some(p) = crate::mock::PEOPLE.iter().find(|p| p.id == id) {
            out.push(Profile {
                id: p.id.to_owned(),
                username: p.username.to_owned(),
                display_name: p.name.to_owned(),
            });
        }
    }
    Ok(Reply::Profiles(out))
}

fn canonical(code: &str) -> Result<String, BackendError> {
    use kizuna_contract_directory::invites::{Parsed, parse};
    match parse(code) {
        Parsed::Code(c) => Ok(c),
        Parsed::Incomplete(why) | Parsed::Wrong(why) => Err(BackendError::Server(why.to_owned())),
    }
}

/// Why `invite` can't be used now, if it can't.
fn usable(invite: &Invite) -> Option<kizuna_contract_directory::invites::Problem> {
    use kizuna_contract_directory::invites::Problem;
    if invite.revoked {
        Some(Problem::Revoked)
    } else if invite.expires_at_ms.is_some_and(|e| e <= now_ms()) {
        Some(Problem::Expired)
    } else if invite.max_uses.is_some_and(|m| invite.uses >= m) {
        Some(Problem::UsedUp)
    } else {
        None
    }
}

/// The mock person is an Admin of `w` (its owner); otherwise a member with
/// the base role.
fn is_admin(w: &Workspace) -> bool {
    w.owner_id == crate::mock::ME
}

/// Who holds `create_channels`: Admins; in a team, every member too.
fn may_create_channels(w: &Workspace) -> bool {
    is_admin(w) || w.kind == WorkspaceKind::Team
}

impl Structure {
    /// `w`'s kind's template, made by its owner when it was made; its
    /// #general keeps the id the workspace already names.
    fn template(w: &Workspace) -> Self {
        let channel = |name: &str, category: Option<&str>, position: i32| Channel {
            id: match &w.default_channel {
                Some(general) if general.name == name => general.id.clone(),
                _ => mock_uuid(),
            },
            workspace_id: w.id.clone(),
            kind: ChannelKind::Text,
            category_id: category.map(str::to_owned),
            name: name.to_owned(),
            topic: String::new(),
            position,
            member_count: w.member_count,
            is_private: false,
            created_by: Some(w.owner_id.clone()),
            created_at_ms: w.created_at_ms,
            can_post: true,
        };
        let mut categories = Vec::new();
        let mut channels = Vec::new();
        match w.kind {
            WorkspaceKind::Team => {
                for (position, (name, posters)) in (0..).zip(conversation::TEAM_CHANNELS) {
                    channels.push((channel(name, None, position), posters));
                }
            }
            WorkspaceKind::Community => {
                for (position, (name, inside)) in (0..).zip(conversation::COMMUNITY_CATEGORIES) {
                    let category = Category {
                        id: mock_uuid(),
                        workspace_id: w.id.clone(),
                        name: name.to_owned(),
                        position,
                    };
                    for (at, (name, posters)) in (0..).zip(inside) {
                        channels.push((channel(name, Some(&category.id), at), *posters));
                    }
                    categories.push(category);
                }
            }
        }
        Self {
            categories,
            channels,
        }
    }

    /// Where the workspace opens: its #general.
    fn general(&self) -> Option<ChannelRef> {
        self.channels
            .iter()
            .find(|(c, _)| c.name == conversation::GENERAL)
            .map(|(c, _)| ChannelRef {
                id: c.id.clone(),
                name: c.name.clone(),
            })
    }
}

/// What the mock people say in a channel's starting history.
const SAID: [&str; 8] = [
    "Morning! Picking up the release notes today.",
    "The build is green again; it was the cache.",
    "Can someone look at the new invite screen before lunch?",
    "Looks right to me. Ship it.",
    "I moved the standup to 10:30 so the late folks can join.",
    "Reminder: the dev server restarts at six.",
    "Thanks, that fixed it.",
    "Does anyone have the notes from Tuesday's call?",
];

/// `n` messages in `channel` by the mock people, seven minutes apart, the
/// last a minute before `now_ms`.
fn seeded(channel: &str, n: u64, now_ms: i64) -> Vec<ChatMessage> {
    const STEP: i64 = 7 * 60_000;
    let people = &crate::mock::PEOPLE[..6];
    (1..=n)
        .map(|seq| {
            let i = usize::try_from(seq).unwrap_or(0);
            let back = i64::try_from(n - seq).unwrap_or(i64::MAX / STEP);
            ChatMessage {
                channel_id: channel.to_owned(),
                id: mock_uuid(),
                seq,
                author_id: people[i % people.len()].id.to_owned(),
                kind: MessageKind::Text(SAID[(i * 5) % SAID.len()].to_owned()),
                created_at_ms: now_ms - 60_000 - back * STEP,
            }
        })
        .collect()
}

/// A random UUID-shaped id (the mock's own things).
fn mock_uuid() -> String {
    let hex = format!("{:016x}{:016x}", fastrand::u64(..), fastrand::u64(..));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(text: &str) -> Command {
        Command::Post {
            conversation: "design".into(),
            text: text.into(),
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn it_connects_then_answers_after_a_round_trip() {
        let t = Instant::now();
        let mut b = MockBackend::new(t);
        assert_eq!(b.status(), Status::Connecting);
        assert_eq!(b.next_wake(), Some(t + CONNECT));
        assert_eq!(
            b.poll(t + CONNECT),
            [Event::Status(Status::Connected { rtt: BASE_RTT })]
        );
        let at = t + CONNECT;
        let id = b.send(post("hi"), at);
        assert!(b.poll(at).is_empty(), "not yet");
        assert_eq!(b.next_wake(), Some(at + BASE_RTT));
        assert_eq!(
            b.poll(at + BASE_RTT),
            [Event::Reply(id, Ok(Reply::Posted { seq: 1001 }))]
        );
        assert_eq!(b.next_wake(), None, "nothing pending");
    }

    #[test]
    fn offline_commands_wait_and_go_out_in_order_when_back() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        assert!(b.simulate(Simulation::Network(Network::Offline), t));
        assert_eq!(b.poll(t), [Event::Status(Status::Offline)]);
        let first = b.send(post("one"), t);
        let second = b.send(post("two"), t);
        assert_eq!(b.poll(t), [Event::Queued(first), Event::Queued(second)]);
        assert_eq!(b.queued(), 2);
        assert_eq!(b.next_wake(), None, "offline: nothing until it's back");

        b.simulate(Simulation::Network(Network::Normal), t);
        assert_eq!(b.poll(t), [Event::Status(Status::Connecting)]);
        let up = t + CONNECT;
        assert_eq!(
            b.poll(up),
            [Event::Status(Status::Connected { rtt: BASE_RTT })]
        );
        assert_eq!(
            b.poll(up + BASE_RTT),
            [
                Event::Reply(first, Ok(Reply::Posted { seq: 1001 })),
                Event::Reply(second, Ok(Reply::Posted { seq: 1002 })),
            ]
        );
    }

    #[test]
    fn high_latency_slows_answers_and_shows_in_the_round_trip() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        b.simulate(Simulation::Network(Network::HighLatency), t);
        assert_eq!(
            b.poll(t),
            [Event::Status(Status::Connected { rtt: HIGH_LATENCY })]
        );
        let id = b.send(Command::Ping, t);
        assert!(b.poll(t + ms(1000)).is_empty());
        assert_eq!(
            b.poll(t + HIGH_LATENCY),
            [Event::Reply(id, Ok(Reply::Pong))]
        );
    }

    #[test]
    fn flaky_fails_every_third_command() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        b.simulate(Simulation::Network(Network::Flaky), t);
        let ids: Vec<_> = (0..6).map(|i| b.send(post(&i.to_string()), t)).collect();
        let failed: Vec<CommandId> = b
            .poll(t + BASE_RTT)
            .into_iter()
            .filter_map(|e| match e {
                Event::Reply(id, Err(_)) => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(failed, [ids[2], ids[5]]);
    }

    #[test]
    fn a_restart_backs_off_then_reconnects_and_resends() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        let id = b.send(post("in flight"), t);
        b.simulate(Simulation::RestartServer, t);
        assert_eq!(
            b.poll(t),
            [Event::Status(Status::Reconnecting {
                attempt: 1,
                retry_at: t + ms(1000)
            })]
        );
        // 1 s: still down; try again 2 s later.
        assert_eq!(
            b.poll(t + ms(1000)),
            [Event::Status(Status::Reconnecting {
                attempt: 2,
                retry_at: t + ms(3000)
            })]
        );
        // 3 s: up (it was down 2.5 s); what was in flight is sent again.
        assert_eq!(
            b.poll(t + ms(3000)),
            [Event::Status(Status::Connected { rtt: BASE_RTT })]
        );
        assert_eq!(
            b.poll(t + ms(3000) + BASE_RTT),
            [Event::Reply(id, Ok(Reply::Posted { seq: 1001 }))],
            "answered once"
        );
    }

    #[test]
    fn posts_past_the_send_limit_are_refused_with_a_wait() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        let ids: Vec<_> = (0..=SEND_BURST)
            .map(|i| b.send(post(&i.to_string()), t))
            .collect();
        let replies = b.poll(t + BASE_RTT);
        let limited: Vec<_> = replies
            .iter()
            .filter_map(|e| match e {
                Event::Reply(id, Err(BackendError::RateLimited { retry_after })) => {
                    Some((*id, *retry_after))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            limited,
            [(ids[SEND_BURST as usize], ms(200))],
            "the 11th waits 200 ms"
        );
        // 200 ms later one more goes through.
        let later = t + ms(200);
        let id = b.send(post("later"), later);
        assert_eq!(
            b.poll(later + BASE_RTT),
            [Event::Reply(id, Ok(Reply::Posted { seq: 1011 }))]
        );
        // Pings are never limited by posts.
        let ping = b.send(Command::Ping, later);
        assert_eq!(
            b.poll(later + BASE_RTT),
            [Event::Reply(ping, Ok(Reply::Pong))]
        );
    }

    #[test]
    fn hitting_the_rate_limit_refuses_posts_for_a_while() {
        let t = Instant::now();
        let mut b = MockBackend::connected();
        assert!(b.simulate(Simulation::RateLimit, t));
        let id = b.send(post("too soon"), t);
        assert_eq!(
            b.poll(t + BASE_RTT),
            [Event::Reply(
                id,
                Err(BackendError::RateLimited {
                    retry_after: RATE_LIMIT_FOR
                })
            )]
        );
        let after = t + RATE_LIMIT_FOR;
        let id = b.send(post("fine now"), after);
        assert!(matches!(b.poll(after + BASE_RTT)[..], [Event::Reply(i, Ok(_))] if i == id));
    }

    #[test]
    fn backoff_doubles_up_to_the_cap() {
        let waits: Vec<u64> = (1..=8).map(|a| MockBackend::backoff(a).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn invites_work_like_the_server_s() {
        use crate::backend::invites::display_code;
        let t = Instant::now();
        let mut b = MockBackend::connected();
        let answer = |b: &mut MockBackend, command: Command| {
            let id = b.send(command, t);
            match b.poll(t + BASE_RTT).pop() {
                Some(Event::Reply(got, result)) if got == id => result,
                other => panic!("an answer, got {other:?}"),
            }
        };
        let Ok(Reply::WorkspaceCreated(mine)) = answer(
            &mut b,
            Command::CreateWorkspace {
                name: "Book club".into(),
                kind: WorkspaceKind::Community,
            },
        ) else {
            panic!("made")
        };
        // Only the offered choices.
        assert!(
            answer(
                &mut b,
                Command::CreateInvite {
                    workspace: mine.id.clone(),
                    expires_in_s: 5,
                    max_uses: 0
                }
            )
            .is_err()
        );
        let Ok(Reply::Invite(made)) = answer(
            &mut b,
            Command::CreateInvite {
                workspace: mine.id.clone(),
                expires_in_s: 3_600,
                max_uses: 1,
            },
        ) else {
            panic!("an invite")
        };
        assert_eq!(made.uses_label(), "0 / 1");
        let Ok(Reply::Invites(list)) = answer(
            &mut b,
            Command::FetchInvites {
                workspace: mine.id.clone(),
            },
        ) else {
            panic!("the list")
        };
        assert_eq!(list, vec![made.clone()]);

        // Someone else's workspace: joined once; again is fine; used up.
        let theirs = Workspace {
            id: mock_uuid(),
            name: "Garden".into(),
            member_count: 4,
            ..mine.clone()
        };
        b.add_invite_to(
            theirs.clone(),
            Invite {
                code: "8XK2PQ7M4D9R".into(),
                workspace_id: theirs.id.clone(),
                max_uses: Some(1),
                ..made.clone()
            },
        );
        let Ok(Reply::Joined(joined)) = answer(
            &mut b,
            Command::AcceptInvite {
                code: "https://x.example/invite/8xk2-pq7m-4d9r".into(),
            },
        ) else {
            panic!("joined")
        };
        assert_eq!((joined.name.as_str(), joined.member_count), ("Garden", 5));
        assert!(matches!(
            answer(
                &mut b,
                Command::AcceptInvite {
                    code: display_code("8XK2PQ7M4D9R")
                }
            ),
            Ok(Reply::Joined(_))
        ));
        let Ok(Reply::Invite(revoked)) = answer(
            &mut b,
            Command::RevokeInvite {
                workspace: mine.id.clone(),
                code: made.code.clone(),
            },
        ) else {
            panic!("revoked")
        };
        assert!(revoked.revoked);
        // Someone else's revoked invite says why, and who to ask.
        let elsewhere = Workspace {
            id: mock_uuid(),
            ..theirs
        };
        b.add_invite_to(
            elsewhere.clone(),
            Invite {
                code: "3RTY0000EXPD".into(),
                workspace_id: elsewhere.id,
                revoked: true,
                ..made
            },
        );
        assert_eq!(
            answer(
                &mut b,
                Command::AcceptInvite {
                    code: "3RTY-0000-EXPD".into()
                }
            ),
            Err(BackendError::Server(
                "This invite no longer works. Ask Ada Okafor for a new one.".into()
            ))
        );
    }

    #[test]
    fn workspaces_are_made_and_listed_like_the_server_does() {
        use crate::backend::WorkspaceKind;
        let t = Instant::now();
        let mut b = MockBackend::connected();
        let answer = |b: &mut MockBackend, command: Command| {
            let id = b.send(command, t);
            match b.poll(t + BASE_RTT).pop() {
                Some(Event::Reply(got, result)) if got == id => result,
                other => panic!("an answer, got {other:?}"),
            }
        };
        let create = |name: &str| Command::CreateWorkspace {
            name: name.into(),
            kind: WorkspaceKind::Team,
        };
        assert_eq!(
            answer(&mut b, create("  ")),
            Err(BackendError::Server("Give the workspace a name.".into()))
        );
        let Ok(Reply::WorkspaceCreated(first)) = answer(&mut b, create(" Book club ")) else {
            panic!("made")
        };
        assert_eq!(
            (first.name.as_str(), first.slug.as_str()),
            ("Book club", "book-club")
        );
        assert_eq!(
            first.default_channel.as_ref().map(|c| c.name.as_str()),
            Some("general")
        );
        let Ok(Reply::WorkspaceCreated(second)) = answer(&mut b, create("Book Club")) else {
            panic!("made")
        };
        assert_eq!(second.slug, "book-club-2");
        let Ok(Reply::MyWorkspaces { workspaces, policy }) =
            answer(&mut b, Command::FetchMyWorkspaces)
        else {
            panic!("listed")
        };
        assert_eq!(workspaces, vec![first, second]);
        assert!(policy.may_create);
    }

    /// Sends `command` and returns its answer.
    fn answer(b: &mut MockBackend, command: Command) -> Result<Reply, BackendError> {
        let t = Instant::now();
        let id = b.send(command, t);
        match b.poll(t + BASE_RTT).pop() {
            Some(Event::Reply(got, result)) if got == id => result,
            other => panic!("an answer, got {other:?}"),
        }
    }

    fn make(b: &mut MockBackend, name: &str, kind: WorkspaceKind) -> Workspace {
        let Ok(Reply::WorkspaceCreated(w)) = answer(
            b,
            Command::CreateWorkspace {
                name: name.into(),
                kind,
            },
        ) else {
            panic!("made")
        };
        w
    }

    fn fetch(b: &mut MockBackend, workspace: &str) -> WorkspaceChannels {
        let Ok(Reply::Channels(list)) = answer(
            b,
            Command::FetchChannels {
                workspace: workspace.into(),
            },
        ) else {
            panic!("the channels")
        };
        list
    }

    fn names(list: &WorkspaceChannels) -> Vec<&str> {
        list.channels.iter().map(|c| c.name.as_str()).collect()
    }

    /// An uncategorised channel of `kind`.
    fn with(workspace: &str, name: &str, kind: ChannelKind, private: bool, topic: &str) -> Command {
        Command::CreateChannel {
            workspace: workspace.into(),
            name: name.into(),
            kind,
            category: None,
            private,
            topic: topic.into(),
        }
    }

    fn text(workspace: &str, name: &str, category: Option<&str>) -> Command {
        Command::CreateChannel {
            workspace: workspace.into(),
            name: name.into(),
            kind: ChannelKind::Text,
            category: category.map(str::to_owned),
            private: false,
            topic: String::new(),
        }
    }

    fn refused(why: &str) -> Result<Reply, BackendError> {
        Err(BackendError::Server(why.to_owned()))
    }

    /// Slice 5.1: a team is Slack-shaped: #general and #random, no
    /// categories; its owner creates channels, checked as the server does.
    #[test]
    fn a_team_starts_with_general_and_random_and_makes_channels() {
        let mut b = MockBackend::connected();
        let team = make(&mut b, "Acme", WorkspaceKind::Team);
        assert_eq!(team.visibility, WorkspaceVisibility::Private);
        let list = fetch(&mut b, &team.id);
        assert_eq!(names(&list), ["general", "random"]);
        assert!(list.categories.is_empty());
        assert_eq!(list.channel_list, ChannelList::Joined);
        assert!(list.may_create_channels && list.may_create_categories);
        assert!(
            list.channels
                .iter()
                .all(|c| c.can_post && c.member_count == 1)
        );
        // The workspace opens on its #general.
        assert_eq!(
            team.default_channel.as_ref().map(|c| c.id.as_str()),
            list.channel_named("general").map(|c| c.id.as_str())
        );

        // Made at the end; once only.
        let Ok(Reply::ChannelCreated(made)) = answer(&mut b, text(&team.id, " plan-2027 ", None))
        else {
            panic!("made")
        };
        assert_eq!((made.name.as_str(), made.position), ("plan-2027", 2));
        assert_eq!(made.created_by.as_deref(), Some(crate::mock::ME));
        assert_eq!(
            answer(&mut b, text(&team.id, "plan-2027", None)),
            refused(&conversation::channel_taken("plan-2027"))
        );
        assert_eq!(
            answer(&mut b, text(&team.id, "Plan 2027", None)),
            refused("Use lowercase letters, digits and hyphens only (no spaces).")
        );
        assert_eq!(
            answer(&mut b, text(&team.id, "x", Some("no-such-category"))),
            refused(crate::backend::channels::NO_SUCH_CATEGORY)
        );
        let forum = with(&team.id, "ideas", ChannelKind::Forum, false, "");
        assert_eq!(answer(&mut b, forum), refused(conversation::KIND_NOT_YET));
        let private = with(&team.id, "secret", ChannelKind::Text, true, "");
        assert_eq!(
            answer(&mut b, private),
            refused(conversation::NO_PRIVATE_YET)
        );
        let topic = "a".repeat(conversation::TOPIC_MAX + 1);
        let long = with(&team.id, "long", ChannelKind::Text, false, &topic);
        assert_eq!(
            answer(&mut b, long),
            refused(crate::backend::channels::TOPIC_TOO_LONG)
        );
        assert_eq!(
            names(&fetch(&mut b, &team.id)),
            ["general", "random", "plan-2027"]
        );

        // Not a member: nothing.
        assert_eq!(
            answer(
                &mut b,
                Command::FetchChannels {
                    workspace: "elsewhere".into()
                }
            ),
            refused(conversation::NOT_A_MEMBER)
        );
        assert_eq!(
            answer(&mut b, text("elsewhere", "hi", None)),
            refused(conversation::NOT_A_MEMBER)
        );
    }

    /// Slice 5.1: a community is Discord-shaped: Information (#rules,
    /// #announcements) and Text channels (#general); categories are unique
    /// whatever their case, and new ones go last.
    #[test]
    fn a_community_starts_with_its_categories_and_makes_more() {
        let mut b = MockBackend::connected();
        let club = make(&mut b, "Book club", WorkspaceKind::Community);
        assert_eq!(club.visibility, WorkspaceVisibility::Public);
        let list = fetch(&mut b, &club.id);
        assert_eq!(list.channel_list, ChannelList::All);
        let sections: Vec<(Option<&str>, Vec<&str>)> = list
            .sections()
            .into_iter()
            .map(|(cat, chans)| {
                (
                    cat.map(|c| c.name.as_str()),
                    chans.iter().map(|c| c.name.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            sections,
            [
                (Some("Information"), vec!["rules", "announcements"]),
                (Some("Text channels"), vec!["general"]),
            ]
        );
        assert!(
            list.channels.iter().all(|c| c.can_post),
            "the owner posts everywhere"
        );

        let Ok(Reply::CategoryCreated(projects)) = answer(
            &mut b,
            Command::CreateCategory {
                workspace: club.id.clone(),
                name: "  Projects ".into(),
            },
        ) else {
            panic!("made")
        };
        assert_eq!((projects.name.as_str(), projects.position), ("Projects", 2));
        assert_eq!(
            answer(
                &mut b,
                Command::CreateCategory {
                    workspace: club.id.clone(),
                    name: "PROJECTS".into(),
                }
            ),
            refused(&conversation::category_taken("Projects"))
        );
        assert_eq!(
            answer(
                &mut b,
                Command::CreateCategory {
                    workspace: club.id.clone(),
                    name: " ".into(),
                }
            ),
            refused("Give the category a name.")
        );
        // In a category, at its end; uncategorised, before every category.
        let info = list.categories[0].id.clone();
        let Ok(Reply::ChannelCreated(faq)) = answer(&mut b, text(&club.id, "faq", Some(&info)))
        else {
            panic!("made")
        };
        assert_eq!(faq.position, 2);
        answer(&mut b, text(&club.id, "lobby", None)).unwrap();
        answer(&mut b, text(&club.id, "plans", Some(&projects.id))).unwrap();
        let list = fetch(&mut b, &club.id);
        assert_eq!(
            names(&list),
            ["lobby", "rules", "announcements", "faq", "general", "plans"]
        );
    }

    /// Slice 5.1: in someone else's community the mock person holds the
    /// base role: no creating, and #rules and #announcements aren't theirs
    /// to post in; in someone else's team they may create channels.
    #[test]
    fn a_member_sees_what_the_base_role_may_do() {
        let mut b = MockBackend::connected();
        let mine = make(&mut b, "Mine", WorkspaceKind::Team);
        let invite = |code: &str, workspace: &Workspace| Invite {
            code: code.into(),
            workspace_id: workspace.id.clone(),
            created_by: "someone".into(),
            created_by_name: "Grace".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 1,
            revoked: false,
        };
        let theirs = |kind: WorkspaceKind| Workspace {
            id: mock_uuid(),
            owner_id: "someone".into(),
            kind,
            member_count: 4,
            default_channel: None,
            ..mine.clone()
        };
        let community = theirs(WorkspaceKind::Community);
        b.add_invite_to(community.clone(), invite("8XK2PQ7M4D9R", &community));
        assert_eq!(
            answer(
                &mut b,
                Command::FetchChannels {
                    workspace: community.id.clone()
                }
            ),
            refused(conversation::NOT_A_MEMBER),
            "not before joining"
        );
        answer(
            &mut b,
            Command::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            },
        )
        .unwrap();
        let list = fetch(&mut b, &community.id);
        assert!(!list.may_create_channels && !list.may_create_categories);
        let posts: Vec<(&str, bool, u32)> = list
            .channels
            .iter()
            .map(|c| (c.name.as_str(), c.can_post, c.member_count))
            .collect();
        assert_eq!(
            posts,
            [
                ("rules", false, 5),
                ("announcements", false, 5),
                ("general", true, 5)
            ]
        );
        assert_eq!(
            answer(&mut b, text(&community.id, "mine", None)),
            refused(conversation::NO_CHANNELS)
        );
        assert_eq!(
            answer(
                &mut b,
                Command::CreateCategory {
                    workspace: community.id.clone(),
                    name: "Mine".into(),
                }
            ),
            refused(conversation::NO_CATEGORIES)
        );

        let team = theirs(WorkspaceKind::Team);
        b.add_invite_to(team.clone(), invite("3RTY0000EXPD", &team));
        answer(
            &mut b,
            Command::AcceptInvite {
                code: "3RTY0000EXPD".into(),
            },
        )
        .unwrap();
        let list = fetch(&mut b, &team.id);
        assert!(list.may_create_channels && !list.may_create_categories);
        assert!(answer(&mut b, text(&team.id, "mine", None)).is_ok());
    }

    #[test]
    fn sessions_are_listed_this_device_first_and_revoked() {
        use crate::backend::RevokeTarget;
        let t = Instant::now();
        let mut b = MockBackend::connected();
        let fetch = |b: &mut MockBackend, at: Instant| {
            let id = b.send(Command::FetchSessions, at);
            match b.poll(at + BASE_RTT).pop() {
                Some(Event::Reply(got, Ok(Reply::Sessions(list)))) if got == id => list,
                other => panic!("the list, got {other:?}"),
            }
        };
        let all = fetch(&mut b, t);
        assert_eq!(all.len(), 5);
        assert!(all[0].is_current && all[1..].iter().all(|s| !s.is_current));
        let phone = all[1].id.clone();
        let one = b.send(Command::RevokeSessions(RevokeTarget::One(phone.clone())), t);
        assert_eq!(
            b.poll(t + BASE_RTT),
            [Event::Reply(one, Ok(Reply::SessionsRevoked(1)))]
        );
        let again = b.send(Command::RevokeSessions(RevokeTarget::One(phone)), t);
        assert_eq!(
            b.poll(t + BASE_RTT),
            [Event::Reply(again, Ok(Reply::SessionsRevoked(0)))],
            "idempotent"
        );
        let this = b.send(
            Command::RevokeSessions(RevokeTarget::One(all[0].id.clone())),
            t,
        );
        assert_eq!(
            b.poll(t + BASE_RTT),
            [Event::Reply(this, Ok(Reply::SessionsRevoked(0)))],
            "not this device"
        );
        assert_eq!(fetch(&mut b, t).len(), 4);
        let rest = b.send(Command::RevokeSessions(RevokeTarget::AllOthers), t);
        assert_eq!(
            b.poll(t + BASE_RTT),
            [Event::Reply(rest, Ok(Reply::SessionsRevoked(3)))]
        );
        assert_eq!(fetch(&mut b, t).len(), 1);
    }

    /// Everything that arrives for `command` within a round trip.
    fn exchange(b: &mut MockBackend, command: Command) -> (CommandId, Vec<Event>) {
        let t = Instant::now();
        let id = b.send(command, t);
        (id, b.poll(t + BASE_RTT))
    }

    fn say(channel: &str, text: &str) -> Command {
        Command::SendMessage {
            channel: channel.into(),
            text: text.into(),
        }
    }

    /// Slice 6.1: sending checks the body and posting rights, sequences
    /// each channel, and posts to subscribers after the reply; subscribing
    /// keeps what can be seen.
    #[test]
    fn messages_are_sent_sequenced_and_pushed_to_subscribers() {
        let mut b = MockBackend::connected();
        let w = make(&mut b, "Acme", WorkspaceKind::Team);
        let list = fetch(&mut b, &w.id);
        let general = list.channel_named("general").unwrap().id.clone();
        let random = list.channel_named("random").unwrap().id.clone();

        // Not subscribed: the reply and the head, no message.
        let (id, events) = exchange(&mut b, say(&general, "  hello  "));
        let Some(Event::Reply(got, Ok(Reply::MessageSent { seq: 1, .. }))) = events.first() else {
            panic!("sent first: {events:?}")
        };
        assert_eq!(*got, id);
        assert!(matches!(
            events.as_slice(),
            [_, Event::Pushed(Push::ChannelHeadAdvanced(h))] if h.channel_id == general && h.last_message_seq == 1
        ));

        let (id, events) = exchange(
            &mut b,
            Command::SubscribeChannels {
                channels: vec![general.clone(), "nowhere".into()],
            },
        );
        assert_eq!(
            events,
            [Event::Reply(
                id,
                Ok(Reply::Subscribed {
                    channels: vec![general.clone()],
                    refused: vec!["nowhere".into()],
                })
            )]
        );
        let (id, events) = exchange(&mut b, say(&general, "again"));
        let Event::Reply(
            _,
            Ok(Reply::MessageSent {
                id: sent, seq: 2, ..
            }),
        ) = &events[0]
        else {
            panic!("sent: {events:?}")
        };
        let Event::Pushed(Push::MessagePosted(m)) = &events[1] else {
            panic!("posted after the reply: {events:?}")
        };
        assert_eq!(
            (&m.id, m.seq, m.text(), m.author_id.as_str()),
            (sent, 2, Some("again"), crate::mock::ME)
        );
        // Sent again with the same id: the same answer, nothing posted.
        let t = Instant::now();
        b.dispatch(id, say(&general, "again"), t);
        let events = b.poll(t + BASE_RTT);
        assert!(
            matches!(
                events.as_slice(),
                [Event::Reply(_, Ok(Reply::MessageSent { seq: 2, .. }))]
            ),
            "{events:?}"
        );
        // Each channel has its own sequence; another channel's isn't pushed.
        let (_, events) = exchange(&mut b, say(&random, "elsewhere"));
        assert!(matches!(
            events.as_slice(),
            [
                Event::Reply(_, Ok(Reply::MessageSent { seq: 1, .. })),
                Event::Pushed(Push::ChannelHeadAdvanced(_))
            ]
        ));

        // The body rule and posting rights, as the server checks them.
        assert_eq!(
            answer(&mut b, say(&general, " \n ")),
            refused(messages::EMPTY_BODY)
        );
        assert_eq!(
            answer(&mut b, say(&general, &"a".repeat(messages::BODY_MAX + 1))),
            refused(messages::BODY_TOO_LONG)
        );
        assert_eq!(
            answer(&mut b, say("nowhere", "hi")),
            refused(messages::CANNOT_POST)
        );
        assert_eq!(
            answer(
                &mut b,
                Command::SubscribeChannels {
                    channels: vec![general; messages::SUBSCRIBE_MAX + 1],
                }
            ),
            refused(messages::TOO_MANY_CHANNELS)
        );
    }

    /// A member of someone's community can't post in #rules; joining moved
    /// #general on (its "joined" message).
    #[test]
    fn members_post_where_the_base_role_may() {
        let mut b = MockBackend::connected();
        let mine = make(&mut b, "Mine", WorkspaceKind::Team);
        let community = Workspace {
            id: mock_uuid(),
            owner_id: "someone".into(),
            kind: WorkspaceKind::Community,
            default_channel: None,
            ..mine
        };
        b.add_invite_to(
            community.clone(),
            Invite {
                code: "8XK2PQ7M4D9R".into(),
                workspace_id: community.id.clone(),
                created_by: "someone".into(),
                created_by_name: "Grace".into(),
                uses: 0,
                max_uses: None,
                expires_at_ms: None,
                created_at_ms: 1,
                revoked: false,
            },
        );
        answer(
            &mut b,
            Command::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            },
        )
        .unwrap();
        let list = fetch(&mut b, &community.id);
        let rules = list.channel_named("rules").unwrap().id.clone();
        let general = list.channel_named("general").unwrap().id.clone();
        assert_eq!(
            answer(&mut b, say(&rules, "hi")),
            refused(messages::CANNOT_POST)
        );
        let (_, events) = exchange(&mut b, say(&general, "hi"));
        assert!(
            matches!(
                &events[0],
                Event::Reply(_, Ok(Reply::MessageSent { seq: 2, .. }))
            ),
            "after the joined message: {events:?}"
        );
    }

    #[test]
    fn profiles_are_the_mock_people_s() {
        let mut b = MockBackend::connected();
        let Ok(Reply::Profiles(found)) = answer(
            &mut b,
            Command::FetchProfiles {
                ids: vec!["mei".into(), "nobody".into(), "mei".into(), "ada".into()],
            },
        ) else {
            panic!("profiles")
        };
        let names: Vec<String> = found.iter().map(Profile::name).collect();
        assert_eq!(names, ["Mei Chen", "Ada Okafor"]);
        assert_eq!(found[0].username, "mei.chen");
        assert_eq!(
            answer(
                &mut b,
                Command::FetchProfiles {
                    ids: vec!["x".into(); profiles::PROFILES_MAX + 1],
                }
            ),
            refused(profiles::TOO_MANY_PROFILES)
        );
    }

    /// Posting counts against the same allowance as the samples' posts.
    #[test]
    fn sending_is_rate_limited() {
        let mut b = MockBackend::connected();
        let w = make(&mut b, "Acme", WorkspaceKind::Team);
        let general = fetch(&mut b, &w.id)
            .channel_named("general")
            .unwrap()
            .id
            .clone();
        let t = Instant::now();
        assert!(b.simulate(Simulation::RateLimit, t));
        let id = b.send(say(&general, "hi"), t);
        assert!(matches!(
            b.poll(t + BASE_RTT).as_slice(),
            [Event::Reply(got, Err(BackendError::RateLimited { .. }))] if *got == id
        ));

        // Slice 6.3: Retry once the limit is over sends it under its id
        // (refused, it kept nothing): posted now, once.
        let later = t + RATE_LIMIT_FOR + Duration::from_secs(1);
        b.resend(id, say(&general, "hi"), later);
        // On its way: left to its first answer.
        b.resend(id, say(&general, "hi"), later);
        let events = b.poll(later + BASE_RTT);
        let replies: Vec<_> = events
            .iter()
            .filter(|e| matches!(e, Event::Reply(..)))
            .collect();
        assert!(
            matches!(
                replies.as_slice(),
                [Event::Reply(got, Ok(Reply::MessageSent { seq: 1, .. }))] if *got == id
            ),
            "{events:?}"
        );
        // Again: the same answer, nothing more posted.
        b.resend(id, say(&general, "hi"), later);
        assert!(matches!(
            b.poll(later + BASE_RTT * 2).as_slice(),
            [Event::Reply(got, Ok(Reply::MessageSent { seq: 1, .. }))] if *got == id
        ));
        // Never sent: can't be sent again.
        b.resend(9_999, say(&general, "hi"), later);
        assert_eq!(
            b.poll(later + BASE_RTT * 2),
            [Event::Reply(
                9_999,
                Err(BackendError::Server(NOT_RESENT.to_owned()))
            )]
        );
    }

    /// Slice 6.3: offline, a command sent again waits in the outbox like a
    /// new one.
    #[test]
    fn a_resend_waits_while_offline() {
        let mut b = MockBackend::connected();
        let t = Instant::now();
        let id = b.send(Command::Ping, t);
        b.poll(t + BASE_RTT);
        b.simulate(Simulation::Network(Network::Offline), t + BASE_RTT);
        b.poll(t + BASE_RTT);
        b.resend(id, Command::Ping, t + BASE_RTT);
        assert_eq!(b.poll(t + BASE_RTT), [Event::Queued(id)]);
        assert_eq!(b.queued(), 1);
    }

    /// Slice 6.2: history pages, read as the server reads them.
    #[test]
    fn history_is_read_in_pages_from_any_anchor() {
        let mut b = MockBackend::connected().with_history(300);
        let w = make(&mut b, "Acme", WorkspaceKind::Team);
        let general = fetch(&mut b, &w.id)
            .channel_named("general")
            .unwrap()
            .id
            .clone();
        let page = |b: &mut MockBackend, anchor: HistoryAnchor, limit: u32| {
            let Ok(Reply::History(h)) = answer(
                b,
                Command::FetchHistory {
                    channel: general.clone(),
                    anchor,
                    limit,
                },
            ) else {
                panic!("a page")
            };
            let seqs: Vec<u64> = h.messages.iter().map(|m| m.seq).collect();
            (
                seqs.first().copied(),
                seqs.last().copied(),
                seqs.len(),
                h.more_before,
                h.more_after,
                h.last_seq,
            )
        };
        let max = messages::HISTORY_PAGE_MAX as usize;
        // The newest page; 0 (and too many) mean a full page.
        assert_eq!(
            page(&mut b, HistoryAnchor::Latest, 0),
            (Some(181), Some(300), max, true, false, 300)
        );
        assert_eq!(page(&mut b, HistoryAnchor::Latest, 10_000).2, max);
        assert_eq!(
            page(&mut b, HistoryAnchor::Before(181), 100),
            (Some(81), Some(180), 100, true, true, 300)
        );
        assert_eq!(
            page(&mut b, HistoryAnchor::Before(30), 100),
            (Some(1), Some(29), 29, false, true, 300)
        );
        assert_eq!(
            page(&mut b, HistoryAnchor::After(250), 100),
            (Some(251), Some(300), 50, true, false, 300)
        );
        assert_eq!(
            page(&mut b, HistoryAnchor::After(300), 100),
            (None, None, 0, true, false, 300)
        );
        assert_eq!(
            page(&mut b, HistoryAnchor::AroundSeq(100), 10),
            (Some(95), Some(104), 10, true, true, 300)
        );
        assert_eq!(
            page(&mut b, HistoryAnchor::AroundSeq(2), 10),
            (Some(1), Some(10), 10, false, true, 300)
        );
        // Around a message by its id; a message that isn't there.
        let Ok(Reply::History(h)) = answer(
            &mut b,
            Command::FetchHistory {
                channel: general.clone(),
                anchor: HistoryAnchor::AroundSeq(299),
                limit: 1,
            },
        ) else {
            panic!("a page")
        };
        assert_eq!(
            page(&mut b, HistoryAnchor::AroundId(h.messages[0].id.clone()), 3),
            (Some(298), Some(300), 3, true, false, 300)
        );
        for gone in [
            HistoryAnchor::AroundSeq(0),
            HistoryAnchor::AroundSeq(301),
            HistoryAnchor::AroundId("nope".into()),
        ] {
            assert_eq!(
                answer(
                    &mut b,
                    Command::FetchHistory {
                        channel: general.clone(),
                        anchor: gone,
                        limit: 0,
                    }
                ),
                refused(messages::NO_SUCH_MESSAGE)
            );
        }

        // What's sent joins the history, after what was there.
        let (_, events) = exchange(&mut b, say(&general, "newest"));
        assert!(matches!(
            events.first(),
            Some(Event::Reply(_, Ok(Reply::MessageSent { seq: 301, .. })))
        ));
        let Ok(Reply::History(h)) = answer(
            &mut b,
            Command::FetchHistory {
                channel: general.clone(),
                anchor: HistoryAnchor::Latest,
                limit: 2,
            },
        ) else {
            panic!("a page")
        };
        assert_eq!(h.messages[1].text(), Some("newest"));
        assert!(h.messages[0].created_at_ms <= h.messages[1].created_at_ms);
        assert!(h.messages[0].text().is_some(), "seeded");

        // A channel that isn't there (or not visible) can't be read; an
        // empty one has no messages yet.
        assert_eq!(
            answer(
                &mut b,
                Command::FetchHistory {
                    channel: "nowhere".into(),
                    anchor: HistoryAnchor::Latest,
                    limit: 0,
                }
            ),
            refused(messages::CANNOT_READ)
        );
        let mut empty = MockBackend::connected();
        let w = make(&mut empty, "Quiet", WorkspaceKind::Team);
        let general = fetch(&mut empty, &w.id)
            .channel_named("general")
            .unwrap()
            .id
            .clone();
        assert_eq!(
            answer(
                &mut empty,
                Command::FetchHistory {
                    channel: general,
                    anchor: HistoryAnchor::Latest,
                    limit: 0,
                }
            ),
            Ok(Reply::History(History::default()))
        );
    }
}
