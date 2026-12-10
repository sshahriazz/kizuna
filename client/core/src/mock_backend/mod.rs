//! A simulated server (slice 1.11): answers every command after a delay,
//! and simulates the faults the Developer menu picks. Deterministic: it
//! reads no clock and draws its ids and invite codes from its own seeded
//! generator, so the same calls at the same times always give the same
//! events. Wall times (messages, workspaces, invites, sessions) count from
//! [`MOCK_EPOCH_MS`] (or [`MockBackend::with_wall_clock`]) by the times
//! the caller passes in, or come from a clock the host hands it
//! ([`MockBackend::with_wall_clock_source`]).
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
//! - **Sleep and wake** (C5.2, `lifecycle`): asleep, the connection goes
//!   and nothing tries to come back; awake, it connects at once, the
//!   backoff starting over; a network change makes a reconnect try at
//!   once.
//! - **Rate limits:** like the server's `send` class (slice 2.3), posts
//!   past [`SEND_BURST`] at once, then [`SEND_PER_SECOND`], are refused
//!   with `RATE_LIMITED` and the wait. *Hit the rate limit* uses up the
//!   allowance for [`RATE_LIMIT_FOR`].
//! - **Errors** are the server's: each an
//!   [`ApiError`](crate::backend::ApiError) with the code the server
//!   gives that refusal, its words and an error id.
//! - **Sessions** (slice 3.3): the mock person's devices
//!   ([`crate::mock::device_sessions`]); revoking takes them off the list,
//!   and this connection hears each one end (`identity.session_revoked`,
//!   which the server tells every session of the person's). Their "last
//!   active" times are counted back from the mock's wall time when the
//!   list is asked for.
//! - **Workspaces, invites** (slices 4.1, 4.2): made, listed and joined as
//!   the server does.
//! - **Channels and categories** (slice 5.1): every workspace starts from
//!   its kind's template (a team #general and #random; a community the
//!   Information and Text channels categories, and its private
//!   #moderators). Its owner (the mock person, in what they made) is an
//!   Admin: may create channels and categories, sees #moderators and posts
//!   everywhere. Elsewhere they hold the base role: in a team they may
//!   create channels, in a community neither; #rules and #announcements
//!   are not theirs to post in, #moderators not theirs to see. Names,
//!   kinds (text and forum), private channels (theirs alone) and
//!   categories are checked as the server checks them.
//! - **Messages** (slice 6.1): subscribing keeps the channels the mock
//!   person can see (refusing the rest, and more than
//!   [`crate::backend::messages::SUBSCRIBE_MAX`] at once). Sending checks
//!   the body and posting rights as the server does, counts against the
//!   posting allowance, gives each channel's messages their own sequence,
//!   and posts to the subscribers (this connection, when it subscribes:
//!   the sender's own sessions hear their messages too) with the
//!   channel's new head, after the reply. Sent again with the same id (on
//!   reconnect, or Retry: [`crate::backend::Backend::resend`], slice 6.3),
//!   it answers the same and posts nothing more; a refused send kept
//!   nothing, so sent again it posts. Joining by invite moves #general on
//!   (its "joined" message). Profiles are the mock people's
//!   ([`crate::mock::PEOPLE`]).
//! - **Conversation** (C21): a channel's settings, joining, leaving and
//!   hiding, details, common channels and search (`channels`); DMs and
//!   group DMs (`dms`); threads and forums (`threads`), each checked and
//!   worded as the server does.
//! - **Messaging** (C22): sends with replies, thread copies and forum
//!   posts, slow mode and held words (`sending`); edits, deletes,
//!   reactions and pins (`changes`); saved and scheduled messages and
//!   drafts (`keeping`); held messages, numbers, typing, search and
//!   resync (`moderation`), routed by `answers`.
//! - **Access** (C20): roles and grants, channel access and mutes, bans,
//!   timeouts, automod, effective permissions and rules screening
//!   (`access`), checked and worded as the server does.
//! - **History** (slice 6.2): each channel keeps its messages; pages are
//!   read from the newest, before or after a seq, or around a seq or a
//!   message, at most [`crate::backend::messages::HISTORY_PAGE_MAX`] at
//!   once, as the server reads them. A channel the mock person can't see
//!   is refused.
//!   [`MockBackend::with_history`] starts every channel with that many
//!   messages by the mock people (tests and the frame bench).
//! - **Conformance** (C32): `client/conformance` runs the same scenarios
//!   against this mock and against a real server; where they disagree the
//!   server is the spec and this is fixed. Its hooks stand in for other
//!   people: [`MockBackend::someone_joins`], [`MockBackend::make_admin`],
//!   [`MockBackend::invite_me`], [`MockBackend::add_invite_to`] and
//!   [`MockBackend::list_community`].
//! - **Read state** (C23): marks, every conversation's position and
//!   mention count (`readstate`), the inbox and the notification
//!   preferences (`inbox`), as the server keeps them; someone mentioning
//!   the person is [`MockBackend::someone_mentions_me`].
//! - **Media** (C24): files, previews and pictures begun, cancelled, read
//!   and listed as the server does (`media`); their bytes through the
//!   hooks [`MockBackend::upload`], [`MockBackend::download`] and
//!   [`MockBackend::send_files`] (`media_transfer`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use crate::time::Moment;

use kizuna_contract_conversation::Posters;

use self::clock::WallClock;
use crate::backend::{
    BackendError, Category, Channel, ChannelId, ChatMessage, Command, CommandId, DeviceSessionId,
    Event, Invite, MessagingReply, Preferences, Push, Reply, Status, Workspace, WorkspaceId,
    WorkspacePolicy,
};

mod access;
mod answers;
mod changes;
mod channels;
mod clock;
mod directory;
mod discover;
mod dms;
mod inbox;
mod keeping;
mod lifecycle;
mod media;
mod media_transfer;
mod members;
mod messaging;
mod moderation;
mod people;
mod readstate;
mod sending;
mod serve;
#[cfg(test)]
mod tests;
mod threads;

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
/// The mock's wall time at its first moment, unless
/// [`MockBackend::with_wall_clock`] says otherwise:
/// 2026-01-01T00:00:00Z, in ms since the Unix epoch.
pub const MOCK_EPOCH_MS: i64 = 1_767_225_600_000;
/// Seeds the mock's ids and invite codes.
const MOCK_SEED: u64 = 0x6b69_7a75_6e61;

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
    tat: Option<Moment>,
}

impl Bucket {
    const EVERY: Duration = Duration::from_millis(1000 / SEND_PER_SECOND as u64);

    fn tolerance() -> Duration {
        Self::EVERY * (SEND_BURST - 1)
    }

    /// Takes one at `now`; `Err(wait)` when over the limit.
    fn take(&mut self, now: Moment) -> Result<(), Duration> {
        let tat = self.tat.map_or(now, |t| t.max(now));
        let ahead = tat.saturating_duration_since(now);
        if ahead > Self::tolerance() {
            return Err(ahead - Self::tolerance());
        }
        self.tat = Some(tat + Self::EVERY);
        Ok(())
    }

    /// Full: nothing passes for `for_`.
    fn exhaust(&mut self, now: Moment, for_: Duration) {
        self.tat = Some(now + Self::tolerance() + for_);
    }
}

/// A command on its way: its answer arrives at `due`.
#[derive(Debug, Clone)]
struct InFlight {
    id: CommandId,
    command: Command,
    due: Moment,
    result: Result<Reply, BackendError>,
}

/// The simulated server. Starts connecting at `now` (see [`MockBackend::new`]).
#[derive(Debug)]
pub struct MockBackend {
    network: Network,
    status: Status,
    /// While connecting: when it is up.
    connect_at: Option<Moment>,
    /// After a restart: when the server is back.
    down_until: Option<Moment>,
    in_flight: Vec<InFlight>,
    outbox: VecDeque<(CommandId, Command)>,
    events: Vec<Event>,
    next_id: CommandId,
    /// Commands dispatched (Flaky fails every third).
    dispatched: u64,
    /// The posting allowance.
    sends: Bucket,
    /// Sessions signed out so far.
    revoked: HashSet<DeviceSessionId>,
    /// The person's preferences (never changed: the defaults, version 0).
    preferences: Preferences,
    /// Workspaces made so far.
    workspaces: Vec<Workspace>,
    /// Invites made (and test ones), each with its workspace.
    invites: Vec<(Invite, Workspace)>,
    /// Who may create them (the mock person is a server admin).
    policy: WorkspacePolicy,
    /// Roles, grants, channel access, sanctions and screening (C20).
    access: access::Access,
    /// Personal invites, sent and received (C19).
    invitations: members::Invitations,
    /// Others' communities on Discover, and the hidden (C19).
    listings: discover::Listings,
    /// The mock person's profile, layout and presence, and whom this
    /// connection watches (C19).
    people: people::People,
    /// Each workspace's channels and categories (by workspace id), and who
    /// may post in each channel.
    channels: HashMap<WorkspaceId, Structure>,
    /// DMs, threads and forums (C21).
    talk: dms::Talk,
    /// Messaging beyond the logs: seqs, changes, pins, saved, drafts…
    /// (C22).
    kept: keeping::Kept,
    /// Read state, the inbox and notification preferences (C23).
    reads: readstate::Reads,
    /// Files, previews and pictures, and download grants (C24).
    media: media::Files,
    /// The channels this connection receives (slice 6.1).
    subscribed: Vec<ChannelId>,
    /// Each channel's messages, oldest first (by channel id): a message's
    /// seq is its place here, counting from 1.
    log: HashMap<ChannelId, Vec<ChatMessage>>,
    /// Messages each channel starts with ([`Self::with_history`]).
    history: u64,
    /// Each message sent, by its command id (the idempotency key): sent
    /// again, the same answer.
    sent: HashMap<CommandId, MessagingReply>,
    /// What the command being answered pushes (moved to `pushes`).
    fresh: Vec<Push>,
    /// Pushes on their way, each arriving at its time (after its reply).
    pushes: Vec<(Moment, Push)>,
    /// Wall time from the caller's `now`.
    clock: WallClock,
    /// The wall time of the command being answered (ms since the epoch).
    now_ms: i64,
    /// Where ids and invite codes come from.
    rng: fastrand::Rng,
}

/// A workspace's channels and categories as the mock server keeps them.
#[derive(Debug, Clone)]
struct Structure {
    categories: Vec<Category>,
    /// With who may post in each, besides Admins. A private channel the
    /// mock person made is theirs (`Everyone`: they are in it); a
    /// community's #moderators (`ModeratorsOnly`) only Admins see.
    channels: Vec<(Channel, Posters)>,
}

impl MockBackend {
    /// A backend that starts connecting at `now` and is up [`CONNECT`] later.
    #[must_use]
    pub fn new(now: Moment) -> Self {
        Self {
            connect_at: Some(now + CONNECT),
            clock: WallClock {
                origin: Some(now),
                unix_ms: MOCK_EPOCH_MS,
                source: None,
            },
            ..Self::at_rest()
        }
    }

    /// Nothing done yet, connecting, with no time seen.
    fn at_rest() -> Self {
        Self {
            network: Network::Normal,
            status: Status::Connecting,
            connect_at: None,
            down_until: None,
            in_flight: Vec::new(),
            outbox: VecDeque::new(),
            events: Vec::new(),
            next_id: 1,
            dispatched: 0,
            sends: Bucket::default(),
            revoked: HashSet::new(),
            preferences: Preferences::default(),
            workspaces: Vec::new(),
            invites: Vec::new(),
            // The server's default: everyone signed in may create one.
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
            access: access::Access::default(),
            invitations: members::Invitations::default(),
            listings: discover::Listings::default(),
            people: people::People::default(),
            channels: HashMap::new(),
            talk: dms::Talk::default(),
            kept: keeping::Kept::default(),
            reads: readstate::Reads::default(),
            media: media::Files::default(),
            subscribed: Vec::new(),
            log: HashMap::new(),
            history: 0,
            sent: HashMap::new(),
            fresh: Vec::new(),
            pushes: Vec::new(),
            clock: WallClock {
                origin: None,
                unix_ms: MOCK_EPOCH_MS,
                source: None,
            },
            now_ms: MOCK_EPOCH_MS,
            rng: fastrand::Rng::with_seed(MOCK_SEED),
        }
    }

    /// The wall time (ms since the Unix epoch) at the mock's first
    /// moment: the `now` given to [`Self::new`], or the first one a
    /// command arrives with. Later times move on from it by the caller's
    /// `now`. Without it, [`MOCK_EPOCH_MS`].
    #[must_use]
    pub fn with_wall_clock(mut self, unix_ms: i64) -> Self {
        self.clock.unix_ms = unix_ms;
        self.now_ms = unix_ms;
        self
    }

    /// Wall times read from the host's clock (`read`: ms since the Unix
    /// epoch) once per command, instead of counted from the caller's
    /// `now`: the app, whose monotonic clock stops while the computer
    /// sleeps. The mock itself still reads no clock; tests leave this out
    /// and stay deterministic.
    #[must_use]
    pub fn with_wall_clock_source(mut self, read: fn() -> i64) -> Self {
        self.clock.source = Some(read);
        self
    }

    /// From now on, who may create workspaces (tests of a server that
    /// says no).
    pub fn set_workspace_policy(&mut self, policy: WorkspacePolicy) {
        self.policy = policy;
    }

    /// Every channel starts with `n` messages by the mock people, a few
    /// minutes apart and ending just before the channel is first read
    /// (tests and the frame bench: a 100,000-message channel).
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
            ..Self::at_rest()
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

    /// Up: everything in the outbox goes out, oldest first.
    fn connect(&mut self, now: Moment) {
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
    fn go(&mut self, id: CommandId, command: Command, now: Moment) {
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
