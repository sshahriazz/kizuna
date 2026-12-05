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

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backend::{
    Backend, BackendError, ChannelRef, Command, CommandId, Event, Invite, Reply, RevokeTarget,
    Status, Workspace, WorkspaceKind, WorkspacePolicy,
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
        }
    }

    /// From now on, who may create workspaces (tests of a server that
    /// says no).
    pub fn set_workspace_policy(&mut self, policy: WorkspacePolicy) {
        self.policy = policy;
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
            Command::Post { .. } => self.sends.take(now).err(),
            Command::Ping
            | Command::FetchSessions
            | Command::RevokeSessions(_)
            | Command::FetchMyWorkspaces
            | Command::CreateWorkspace { .. }
            | Command::CreateInvite { .. }
            | Command::FetchInvites { .. }
            | Command::RevokeInvite { .. }
            | Command::AcceptInvite { .. } => None,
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
            }
        };
        self.in_flight.push(InFlight {
            id,
            command,
            due: now + self.network.rtt(),
            result,
        });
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
        let made = Workspace {
            id: mock_uuid(),
            slug,
            name,
            kind,
            owner_id: crate::mock::ME.to_owned(),
            default_channel: Some(ChannelRef {
                id: mock_uuid(),
                name: "general".into(),
            }),
            member_count: 1,
            created_at_ms: now_ms,
            joined_at_ms: now_ms,
        };
        self.workspaces.push(made.clone());
        Ok(Reply::WorkspaceCreated(made))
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
        Ok(Reply::Joined(joined))
    }

    /// Tests: an invite to someone else's `workspace` (one the mock person
    /// isn't in), so joining can be tried.
    pub fn add_invite_to(&mut self, workspace: Workspace, invite: Invite) {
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

    /// The connection dropped: what was in flight goes back to the outbox
    /// (in order), to be sent again.
    fn drop_in_flight(&mut self) {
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
        if self.status.is_connected() {
            self.dispatch(id, command, now);
        } else {
            self.outbox.push_back((id, command));
            self.events.push(Event::Queued(id));
        }
        id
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
        std::mem::take(&mut self.events)
    }

    fn next_wake(&self) -> Option<Instant> {
        let mut next = self.in_flight.iter().map(|f| f.due).min();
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
}
