//! The live connection (slice 2.3; docs/02 §8, §9): one WebSocket to the
//! server's gateway, kept open, behind the same [`Backend`] calls as the
//! mock.
//!
//! The socket lives on its own thread with a small Tokio runtime; the app
//! talks to it through channels and is woken by [`Backend::news`]. What it
//! does:
//!
//! - **Connect:** `Hello` with this build's version; `Welcome` brings
//!   [`Event::Welcome`] and `Connected` (the first round trip is the
//!   `Hello` → `Welcome` time).
//! - **Heartbeats:** every interval the server named it sends a
//!   `Heartbeat` and a ping (the round trip shown in the status bar). A
//!   server silent for 2½ intervals is gone: reconnect.
//! - **Reconnect:** full-jitter backoff ([`BACKOFF_BASE`] doubling, up to
//!   [`BACKOFF_MAX`]); a server that says when (`Control.Reconnect`, HTTP
//!   429 `Retry-After`) is believed. Retry (`retry_now`) skips the wait.
//! - **Outbox:** commands sent while not connected are `Queued` and go out
//!   once it is; commands without an answer when the connection dropped go
//!   again, with the same idempotency key.
//! - **Retry** ([`Backend::resend`], slice 6.3): a command the server
//!   refused goes again under its own id, so with its own key (the key is
//!   the run's prefix ‖ the id): a send that did commit (its answer lost)
//!   is answered with its first result, never posted twice.
//! - **Too old:** `Control.UpdateRequired` brings
//!   [`Event::UpdateRequired`] and it stops trying until Retry.
//! - **Signed in:** `Hello` carries the session token ([`Backend::set_session`],
//!   which reconnects at once); `Welcome` names the person. A token the
//!   server no longer takes (`Control.SignedOut`) brings
//!   [`Event::SignedOut`], and it connects again signed out (ping only).
//!
//! **Time:** the thread keeps this computer's `Instant`s; the app's
//! [`Moment`]s are its own. A reconnect's time crosses over at
//! [`Backend::poll`], as the wait left after the caller's `now`.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Frame, Heartbeat, MAX_FRAME_BYTES, decode, encode, frame,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, mpsc};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

use kizuna_contract_conversation as conversation;
use kizuna_contract_directory as directory;
use kizuna_contract_identity::profiles;
use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_contract_messaging as messaging;

use crate::gateway::{endpoint, hello, server_name, tls_config, ws_url};
use kizuna_client_core::backend::{
    Backend, BackendError, Category, Channel, ChannelHead, ChannelKind, ChannelList, ChannelRef,
    ChatMessage, Command, CommandId, DeviceSession, Event, History, HistoryAnchor, Id, IdError,
    Invite, MessageKind, Profile, Push, Refusal, Reply, RevokeTarget, ServerInfo, SignedOutReason,
    Status, Workspace, WorkspaceChannels, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_client_core::time::Moment;

/// Opening a connection (TCP, TLS, upgrade, `Welcome`) gives up after this.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The first reconnect waits up to twice this; each attempt doubles it…
pub const BACKOFF_BASE: Duration = Duration::from_millis(250);
/// …up to this.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// When the server names no heartbeat interval.
const DEFAULT_HEARTBEAT: Duration = Duration::from_secs(25);
/// The connection's own pings (round trip) have this bit in their id, so
/// they never meet the app's commands.
const PING_BIT: u64 = 1 << 63;

/// The bytes under the socket: plain TCP or TLS.
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
type Ws = WebSocketStream<Box<dyn Io>>;

/// From the app to the connection thread.
enum ToConn {
    Send(CommandId, Command),
    RetryNow,
    /// Connect as this session from now on (`None`: signed out).
    Session(Option<String>),
}

/// A connection to the server's gateway. Dropping it closes the socket
/// and ends its thread.
pub struct LiveBackend {
    to_conn: mpsc::UnboundedSender<ToConn>,
    events: std_mpsc::Receiver<FromConn>,
    news: Arc<Notify>,
    status: Status,
    next_id: CommandId,
    /// Answers made here (the thread is gone).
    local: Vec<Event>,
}

impl LiveBackend {
    /// Starts connecting to the server at `base_url` (`http(s)://…`) as
    /// this build.
    ///
    /// # Errors
    /// The address is not a server address, or the thread can't start.
    pub fn start(base_url: &str) -> Result<Self, String> {
        Self::start_as(base_url, kizuna_build_info::RELEASE)
    }

    /// [`LiveBackend::start`] claiming to be `client_version` (tests).
    ///
    /// # Errors
    /// As [`LiveBackend::start`].
    pub fn start_as(base_url: &str, client_version: &str) -> Result<Self, String> {
        Self::start_with(base_url, client_version, None)
    }

    /// [`LiveBackend::start_as`], signed in as `session_token` from the
    /// first `Hello`.
    ///
    /// # Errors
    /// As [`LiveBackend::start`].
    pub fn start_with(
        base_url: &str,
        client_version: &str,
        session_token: Option<String>,
    ) -> Result<Self, String> {
        let url = ws_url(base_url)?;
        endpoint(&url)?;
        let (to_conn, rx) = mpsc::unbounded_channel();
        let (tx, events) = std_mpsc::channel();
        let news = Arc::new(Notify::new());
        let conn = Conn {
            url,
            client_version: client_version.to_owned(),
            session_token,
            rx,
            out: Out {
                tx,
                news: news.clone(),
            },
            outbox: VecDeque::new(),
            in_flight: BTreeMap::new(),
            key_prefix: fastrand::u64(..).to_be_bytes(),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("can't start the connection ({e})"))?;
        std::thread::Builder::new()
            .name("kizuna-live".to_owned())
            .spawn(move || runtime.block_on(conn.run()))
            .map_err(|e| format!("can't start the connection ({e})"))?;
        Ok(Self {
            to_conn,
            events,
            news,
            status: Status::Connecting,
            next_id: 1,
            local: Vec::new(),
        })
    }
}

impl Backend for LiveBackend {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        if self.to_conn.send(ToConn::Send(id, command)).is_err() {
            self.local
                .push(Event::Reply(id, Err(Refusal::NotConnected.into())));
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, _now: Moment) {
        let why = if id == 0 || id >= self.next_id {
            Refusal::NotResent
        } else if self.to_conn.send(ToConn::Send(id, command)).is_err() {
            Refusal::NotConnected
        } else {
            return;
        };
        self.local.push(Event::Reply(id, Err(why.into())));
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.local);
        let read = Instant::now();
        events.extend(self.events.try_iter().map(|from| from.at(now, read)));
        for event in &events {
            if let Event::Status(status) = event {
                self.status = *status;
            }
        }
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        None
    }

    fn status(&self) -> Status {
        self.status
    }

    fn retry_now(&mut self, _now: Moment) {
        let _ = self.to_conn.send(ToConn::RetryNow);
    }

    fn set_session(&mut self, token: Option<String>) {
        let _ = self.to_conn.send(ToConn::Session(token));
    }

    fn news(&self) -> Option<Arc<Notify>> {
        Some(self.news.clone())
    }
}

/// What the connection thread hands the app: an event, or the reconnect
/// it waits for, timed on this computer's clock.
enum FromConn {
    Event(Event),
    Reconnecting { attempt: u32, retry_at: Instant },
}

impl FromConn {
    /// The event, polled at the caller's `now` when this computer's clock
    /// read `read`: a reconnect is due after the wait it has left.
    fn at(self, now: Moment, read: Instant) -> Event {
        match self {
            Self::Event(event) => event,
            Self::Reconnecting { attempt, retry_at } => Event::Status(Status::Reconnecting {
                attempt,
                retry_at: now + retry_at.saturating_duration_since(read),
            }),
        }
    }
}

/// Events to the app, and the nudge to come and get them.
struct Out {
    tx: std_mpsc::Sender<FromConn>,
    news: Arc<Notify>,
}

impl Out {
    fn emit(&self, event: Event) {
        self.hand_over(FromConn::Event(event));
    }

    /// Lost; trying again (`attempt` from 1) at `retry_at`.
    fn reconnecting(&self, attempt: u32, retry_at: Instant) {
        self.hand_over(FromConn::Reconnecting { attempt, retry_at });
    }

    fn hand_over(&self, from: FromConn) {
        let _ = self.tx.send(from);
        self.news.notify_one();
    }
}

/// How a connection (or an attempt at one) ended.
#[derive(Debug)]
enum End {
    /// Gone; try again after this long (else back off).
    Lost(Option<Duration>),
    UpdateRequired {
        min_client_version: String,
        release_url: String,
    },
    /// The server no longer takes the session: go on signed out.
    SignedOut(SignedOutReason),
    /// Connect again now (the session changed).
    Restart,
    /// The app dropped the backend.
    Stop,
}

/// The connection thread's state.
struct Conn {
    url: String,
    client_version: String,
    /// Secret: only ever in `Hello`.
    session_token: Option<String>,
    rx: mpsc::UnboundedReceiver<ToConn>,
    out: Out,
    /// Not sent yet, oldest first.
    outbox: VecDeque<(CommandId, Command)>,
    /// Sent and not answered: sent again on the next connection.
    in_flight: BTreeMap<CommandId, Command>,
    /// With the command id, the idempotency key (random per run, so two
    /// runs never share keys).
    key_prefix: [u8; 8],
}

impl Conn {
    async fn run(mut self) {
        let mut attempt = 0u32;
        loop {
            let end = match self.connect().await {
                Ok((ws, info, rtt)) => {
                    attempt = 0;
                    self.session(ws, info, rtt).await
                }
                Err(end) => end,
            };
            match end {
                End::Stop => return,
                End::Restart => {
                    attempt = 0;
                    self.out.emit(Event::Status(Status::Connecting));
                }
                End::SignedOut(reason) => {
                    self.session_token = None;
                    self.out.emit(Event::SignedOut(reason));
                    attempt = 0;
                    self.out.emit(Event::Status(Status::Connecting));
                }
                End::UpdateRequired {
                    min_client_version,
                    release_url,
                } => {
                    self.out.emit(Event::UpdateRequired {
                        min_client_version,
                        release_url,
                    });
                    if !self.wait(None).await {
                        return;
                    }
                    attempt = 0;
                    self.out.emit(Event::Status(Status::Connecting));
                }
                End::Lost(after) => {
                    attempt = attempt.saturating_add(1);
                    let delay = after.unwrap_or_else(|| backoff(attempt));
                    self.out.reconnecting(attempt, Instant::now() + delay);
                    if !self.wait(Some(delay)).await {
                        return;
                    }
                }
            }
        }
    }

    /// Waits `delay` (or until Retry when `None`), queueing what the app
    /// sends meanwhile; false when the app is gone.
    async fn wait(&mut self, delay: Option<Duration>) -> bool {
        let sleep = tokio::time::sleep(delay.unwrap_or(Duration::MAX / 4));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep, if delay.is_some() => return true,
                message = self.rx.recv() => match message {
                    None => return false,
                    Some(ToConn::RetryNow) => return true,
                    Some(ToConn::Session(token)) => {
                        self.session_token = token;
                        return true;
                    }
                    Some(ToConn::Send(id, command)) => self.queue(id, command),
                },
            }
        }
    }

    /// Waits for the connection. A command already waiting or on its way
    /// (sent again under its id) is left to its first answer.
    fn queue(&mut self, id: CommandId, command: Command) {
        if self.waiting(id) {
            return;
        }
        self.outbox.push_back((id, command));
        self.out.emit(Event::Queued(id));
    }

    /// Command `id` waits in the outbox or is unanswered.
    fn waiting(&self, id: CommandId) -> bool {
        self.in_flight.contains_key(&id) || self.outbox.iter().any(|(queued, _)| *queued == id)
    }

    /// One attempt, queueing what the app sends meanwhile.
    async fn connect(&mut self) -> Result<(Ws, ServerInfo, Duration), End> {
        let (url, client_version) = (self.url.clone(), self.client_version.clone());
        let token = self.session_token.clone();
        let opening = open(&url, &client_version, token.as_deref());
        tokio::pin!(opening);
        loop {
            tokio::select! {
                opened = &mut opening => return opened,
                message = self.rx.recv() => match message {
                    None => return Err(End::Stop),
                    Some(ToConn::RetryNow) => {}
                    Some(ToConn::Session(token)) => {
                        self.session_token = token;
                        return Err(End::Restart);
                    }
                    Some(ToConn::Send(id, command)) => self.queue(id, command),
                },
            }
        }
    }

    /// Runs an open connection until it ends.
    async fn session(&mut self, mut ws: Ws, info: ServerInfo, rtt: Duration) -> End {
        let heartbeat = info.heartbeat_interval;
        self.out.emit(Event::Welcome(info));
        self.out.emit(Event::Status(Status::Connected { rtt }));

        // Unanswered commands go again (same ids, same keys), then the outbox.
        while let Some((id, command)) = self.outbox.pop_front() {
            self.in_flight.insert(id, command);
        }
        let pending: Vec<(CommandId, Command)> = self
            .in_flight
            .iter()
            .map(|(id, command)| (*id, command.clone()))
            .collect();
        for (id, command) in pending {
            if self.send_command(&mut ws, id, &command).await.is_err() {
                return End::Lost(None);
            }
        }

        let start = tokio::time::Instant::now() + heartbeat;
        let mut tick = tokio::time::interval_at(start, heartbeat);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_heard = Instant::now();
        let mut pings: HashMap<u64, Instant> = HashMap::new();
        let mut next_ping = PING_BIT;

        loop {
            tokio::select! {
                message = self.rx.recv() => match message {
                    None => {
                        let _ = ws.close(None).await;
                        return End::Stop;
                    }
                    Some(ToConn::RetryNow) => {}
                    Some(ToConn::Session(token)) => {
                        self.session_token = token;
                        let _ = ws.close(None).await;
                        return End::Restart;
                    }
                    Some(ToConn::Send(id, _)) if self.waiting(id) => {}
                    Some(ToConn::Send(id, command)) => {
                        self.in_flight.insert(id, command.clone());
                        if self.send_command(&mut ws, id, &command).await.is_err() {
                            return End::Lost(None);
                        }
                    }
                },
                _ = tick.tick() => {
                    if last_heard.elapsed() >= heartbeat * 5 / 2 {
                        return End::Lost(None);
                    }
                    next_ping = (next_ping + 1) | PING_BIT;
                    pings.retain(|_, sent| sent.elapsed() < heartbeat * 5 / 2);
                    pings.insert(next_ping, Instant::now());
                    let sent = send(&mut ws, &frame(Body::Heartbeat(Heartbeat::default()))).await;
                    let pinged = sent.is_ok() && send(&mut ws, &wire(next_ping, None, &Command::Ping)).await.is_ok();
                    if !pinged {
                        return End::Lost(None);
                    }
                }
                message = ws.next() => {
                    let bytes = match message {
                        Some(Ok(Message::Binary(bytes))) => bytes,
                        Some(Ok(Message::Close(_)) | Err(_)) | None => return End::Lost(None),
                        Some(Ok(_)) => {
                            last_heard = Instant::now();
                            continue;
                        }
                    };
                    last_heard = Instant::now();
                    let Ok(received) = decode(&bytes) else {
                        let _ = ws.close(None).await;
                        return End::Lost(None);
                    };
                    match received.body {
                        Some(Body::Reply(answer)) => {
                            if answer.req_id & PING_BIT != 0 {
                                if let Some(sent) = pings.remove(&answer.req_id) {
                                    self.out.emit(Event::Status(Status::Connected { rtt: sent.elapsed() }));
                                }
                            } else if let Some(command) = self.in_flight.remove(&answer.req_id) {
                                self.out.emit(Event::Reply(answer.req_id, result(&command, answer.result)));
                            }
                        }
                        Some(Body::Control(c)) => match c.action {
                            Some(control::Action::Reconnect(r)) => {
                                let _ = ws.close(None).await;
                                return End::Lost(Some(spread(r.after_ms)));
                            }
                            Some(control::Action::UpdateRequired(u)) => {
                                let _ = ws.close(None).await;
                                return End::UpdateRequired {
                                    min_client_version: u.min_client_version,
                                    release_url: u.release_url,
                                };
                            }
                            Some(control::Action::SignedOut(s)) => {
                                let _ = ws.close(None).await;
                                return End::SignedOut(signed_out_reason(s.reason()));
                            }
                            // Resync arrives with its slice.
                            _ => {}
                        },
                        Some(Body::Event(e)) => {
                            if let Some(push) = pushed(&e.r#type, &e.payload) {
                                self.out.emit(Event::Pushed(push));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    async fn send_command(
        &self,
        ws: &mut Ws,
        id: CommandId,
        command: &Command,
    ) -> Result<(), tungstenite::Error> {
        let mut key = self.key_prefix.to_vec();
        key.extend_from_slice(&id.to_be_bytes());
        send(ws, &wire(id, Some(key), command)).await
    }
}

/// Opens a connection and says hello: the socket, who the server is, and
/// the round trip.
async fn open(
    url: &str,
    client_version: &str,
    token: Option<&str>,
) -> Result<(Ws, ServerInfo, Duration), End> {
    match tokio::time::timeout(CONNECT_TIMEOUT, try_open(url, client_version, token)).await {
        Ok(opened) => opened,
        Err(_) => Err(End::Lost(None)),
    }
}

async fn try_open(
    url: &str,
    client_version: &str,
    token: Option<&str>,
) -> Result<(Ws, ServerInfo, Duration), End> {
    let lost = |_| End::Lost(None);
    let (host, port, secure) = endpoint(url).map_err(lost)?;
    let tcp = tokio::net::TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|_| End::Lost(None))?;
    let _ = tcp.set_nodelay(true);
    let stream: Box<dyn Io> = if secure {
        let tls = tokio_rustls::TlsConnector::from(tls_config().map_err(lost)?)
            .connect(server_name(&host).map_err(lost)?, tcp)
            .await
            .map_err(|_| End::Lost(None))?;
        Box::new(tls)
    } else {
        Box::new(tcp)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let (mut ws, _) = tokio_tungstenite::client_async_with_config(url, stream, Some(config))
        .await
        .map_err(|e| match e {
            tungstenite::Error::Http(response) if response.status().as_u16() == 429 => {
                End::Lost(Some(retry_after(response.headers())))
            }
            _ => End::Lost(None),
        })?;

    let started = Instant::now();
    send(&mut ws, &hello(client_version, token))
        .await
        .map_err(|_| End::Lost(None))?;
    loop {
        let bytes = match ws.next().await {
            Some(Ok(Message::Binary(bytes))) => bytes,
            Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(End::Lost(None)),
            Some(Ok(_)) => continue,
        };
        let answer = decode(&bytes).map_err(|_| End::Lost(None))?;
        return match answer.body {
            Some(Body::Welcome(w)) => {
                let rtt = started.elapsed();
                let info = ServerInfo {
                    server_version: w.server_version,
                    protocol: w.protocol,
                    min_client_version: w.min_client_version,
                    heartbeat_interval: match w.heartbeat_interval_ms {
                        0 => DEFAULT_HEARTBEAT,
                        ms => Duration::from_millis(ms.into()),
                    },
                    session_id: hex(&w.session_id),
                    principal_id: Id::from_wire_optional(&w.principal_id).map_err(|e| {
                        warn(&format!("a welcome with a bad principal id: {e}"));
                        End::Lost(None)
                    })?,
                };
                Ok((ws, info, rtt))
            }
            Some(Body::Control(c)) => Err(match c.action {
                Some(control::Action::UpdateRequired(u)) => End::UpdateRequired {
                    min_client_version: u.min_client_version,
                    release_url: u.release_url,
                },
                Some(control::Action::Reconnect(r)) => End::Lost(Some(spread(r.after_ms))),
                Some(control::Action::SignedOut(s)) => {
                    End::SignedOut(signed_out_reason(s.reason()))
                }
                _ => End::Lost(None),
            }),
            _ => Err(End::Lost(None)),
        };
    }
}

async fn send(ws: &mut Ws, f: &Frame) -> Result<(), tungstenite::Error> {
    ws.send(Message::Binary(encode(f).into())).await
}

/// The command as it goes on the wire.
fn wire(req_id: u64, idempotency_key: Option<Vec<u8>>, command: &Command) -> Frame {
    let (r#type, payload) = match command {
        Command::Ping => ("gateway.ping", Vec::new()),
        Command::Post { .. } => ("messaging.send", Vec::new()),
        Command::FetchSessions => (
            sessions::FETCH_SESSIONS,
            sessions::FetchSessions {}.encode_to_vec(),
        ),
        Command::RevokeSessions(target) => (
            sessions::REVOKE_SESSION,
            sessions::RevokeSession {
                target: Some(match target {
                    RevokeTarget::One(id) => sessions::Target::SessionId(id.to_wire()),
                    RevokeTarget::AllOthers => sessions::Target::AllOthers(true),
                }),
            }
            .encode_to_vec(),
        ),
        Command::FetchMyWorkspaces => (
            directory::FETCH_MY_WORKSPACES,
            directory::FetchMyWorkspaces {}.encode_to_vec(),
        ),
        Command::CreateWorkspace { name, kind } => (
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: name.clone(),
                kind: match kind {
                    WorkspaceKind::Team => directory::Kind::Team,
                    WorkspaceKind::Community => directory::Kind::Community,
                }
                .into(),
            }
            .encode_to_vec(),
        ),
        Command::CreateInvite {
            workspace,
            expires_in_s,
            max_uses,
        } => (
            directory::CREATE_INVITE,
            directory::CreateInvite {
                workspace_id: workspace.to_wire(),
                expires_in_s: *expires_in_s,
                max_uses: *max_uses,
            }
            .encode_to_vec(),
        ),
        Command::FetchInvites { workspace } => (
            directory::FETCH_INVITES,
            directory::FetchInvites {
                workspace_id: workspace.to_wire(),
            }
            .encode_to_vec(),
        ),
        Command::RevokeInvite { workspace, code } => (
            directory::REVOKE_INVITE,
            directory::RevokeInvite {
                workspace_id: workspace.to_wire(),
                code: code.clone(),
            }
            .encode_to_vec(),
        ),
        Command::AcceptInvite { code } => (
            directory::ACCEPT_INVITE,
            directory::AcceptInvite { code: code.clone() }.encode_to_vec(),
        ),
        Command::FetchChannels { workspace } => (
            conversation::FETCH_CHANNELS,
            conversation::FetchChannels {
                workspace_id: workspace.to_wire(),
            }
            .encode_to_vec(),
        ),
        Command::CreateChannel {
            workspace,
            name,
            kind,
            category,
            private,
            topic,
        } => (
            conversation::CREATE_CHANNEL,
            conversation::CreateChannel {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
                kind: kind.to_wire().into(),
                category_id: optional_id(*category),
                private: *private,
                topic: topic.clone(),
                // Who to add arrives with the desktop's private channels (5.2).
                member_ids: Vec::new(),
            }
            .encode_to_vec(),
        ),
        Command::CreateCategory { workspace, name } => (
            conversation::CREATE_CATEGORY,
            conversation::CreateCategory {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
            }
            .encode_to_vec(),
        ),
        Command::SubscribeChannels { channels } => (
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: channels.iter().map(|c| c.to_wire()).collect(),
            }
            .encode_to_vec(),
        ),
        Command::SendMessage { channel, text } => (
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: channel.to_wire(),
                body: Some(messaging::Body {
                    text: text.clone(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
        Command::FetchProfiles { ids } => (
            profiles::FETCH_PROFILES,
            profiles::FetchProfiles {
                principal_ids: ids.iter().map(|id| id.to_wire()).collect(),
            }
            .encode_to_vec(),
        ),
        Command::FetchHistory {
            channel,
            anchor,
            limit,
        } => (
            messaging::FETCH_HISTORY,
            messaging::FetchHistory {
                channel_id: channel.to_wire(),
                anchor: Some(match anchor {
                    HistoryAnchor::Latest => {
                        messaging::fetch_history::Anchor::Latest(messaging::Latest {})
                    }
                    HistoryAnchor::Before(seq) => messaging::fetch_history::Anchor::BeforeSeq(*seq),
                    HistoryAnchor::After(seq) => messaging::fetch_history::Anchor::AfterSeq(*seq),
                    HistoryAnchor::AroundSeq(seq) => {
                        messaging::fetch_history::Anchor::AroundSeq(*seq)
                    }
                    HistoryAnchor::AroundId(id) => {
                        messaging::fetch_history::Anchor::AroundId(id.to_wire())
                    }
                }),
                limit: *limit,
            }
            .encode_to_vec(),
        ),
    };
    frame(Body::Command(kizuna_contract_envelope::Command {
        req_id,
        idempotency_key: idempotency_key.unwrap_or_default(),
        r#type: r#type.to_owned(),
        payload,
        ..kizuna_contract_envelope::Command::default()
    }))
}

fn not_understood() -> BackendError {
    BackendError::NotUnderstood
}

/// The wire's empty bytes for an id that isn't there (proto3's "not
/// sent"); an id that is goes as its 16 bytes.
fn optional_id<T>(id: Option<Id<T>>) -> Vec<u8> {
    id.map_or_else(Vec::new, Id::to_wire)
}

/// An id the wire must carry.
fn id<T>(bytes: &[u8]) -> Result<Id<T>, IdError> {
    Id::from_wire(bytes)
}

/// An id the wire may leave out (empty: `None`).
fn maybe_id<T>(bytes: &[u8]) -> Result<Option<Id<T>>, IdError> {
    Id::from_wire_optional(bytes)
}

/// Every item of a list, or the first bad id among them.
fn all<W, T>(list: Vec<W>, each: impl FnMut(W) -> Result<T, IdError>) -> Result<Vec<T>, IdError> {
    list.into_iter().map(each).collect()
}

/// A session as the app keeps it.
fn device_session(s: sessions::Session) -> Result<DeviceSession, IdError> {
    Ok(DeviceSession {
        id: id(&s.id)?,
        platform: s.platform(),
        device_name: s.device_name,
        app_version: s.app_version,
        place: s.place,
        last_seen_at_ms: s.last_seen_at_ms,
        is_current: s.is_current,
    })
}

/// An invite as the app keeps it.
fn invite(i: directory::Invite) -> Result<Invite, IdError> {
    Ok(Invite {
        workspace_id: id(&i.workspace_id)?,
        created_by: id(&i.created_by)?,
        created_by_name: i.created_by_name,
        uses: i.uses,
        max_uses: (i.max_uses > 0).then_some(i.max_uses),
        expires_at_ms: (i.expires_at_ms > 0).then_some(i.expires_at_ms),
        created_at_ms: i.created_at_ms,
        revoked: i.revoked_at_ms > 0,
        code: i.code,
    })
}

/// A workspace as the app keeps it.
fn workspace(w: directory::Workspace) -> Result<Workspace, IdError> {
    let visibility = match w.visibility() {
        directory::Visibility::Public => WorkspaceVisibility::Public,
        directory::Visibility::Private | directory::Visibility::Unspecified => {
            WorkspaceVisibility::Private
        }
    };
    let kind = match w.kind() {
        directory::Kind::Community => WorkspaceKind::Community,
        directory::Kind::Team | directory::Kind::Unspecified => WorkspaceKind::Team,
    };
    let default_channel = match w.default_channel {
        Some(c) => Some(ChannelRef {
            id: id(&c.id)?,
            name: c.name,
        }),
        None => None,
    };
    Ok(Workspace {
        visibility,
        id: id(&w.id)?,
        kind,
        owner_id: id(&w.owner_id)?,
        default_channel,
        slug: w.slug,
        name: w.name,
        member_count: w.member_count,
        created_at_ms: w.created_at_ms,
        joined_at_ms: w.me.map_or(0, |m| m.joined_at_ms),
    })
}

/// A category as the app keeps it.
fn category(c: conversation::Category) -> Result<Category, IdError> {
    Ok(Category {
        id: id(&c.id)?,
        workspace_id: id(&c.workspace_id)?,
        name: c.name,
        position: c.position,
    })
}

/// A channel as the app keeps it (no category: uncategorised).
fn channel(c: conversation::Channel) -> Result<Channel, IdError> {
    Ok(Channel {
        id: id(&c.id)?,
        workspace_id: id(&c.workspace_id)?,
        kind: ChannelKind::from_wire(c.kind()),
        category_id: maybe_id(&c.category_id)?,
        created_by: maybe_id(&c.created_by)?,
        name: c.name,
        topic: c.topic,
        position: c.position,
        member_count: c.member_count,
        is_private: c.is_private,
        created_at_ms: c.created_at_ms,
        can_post: c.can_post,
    })
}

/// A workspace's channels as the app keeps them, in the sidebar's order
/// (sorted again here, whatever order they came in).
fn workspace_channels(list: conversation::Channels) -> Result<WorkspaceChannels, IdError> {
    let mut out = WorkspaceChannels {
        workspace_id: id(&list.workspace_id)?,
        channel_list: match list.channel_list() {
            conversation::ChannelList::All => ChannelList::All,
            conversation::ChannelList::Joined | conversation::ChannelList::Unspecified => {
                ChannelList::Joined
            }
        },
        categories: all(list.categories, category)?,
        channels: all(list.channels, channel)?,
        may_create_channels: list.may_create_channels,
        may_create_categories: list.may_create_categories,
    };
    out.sort();
    Ok(out)
}

/// A message as the app keeps it; `None` for one this build doesn't know
/// how to show (a kind or system event from a newer server, or one without
/// its body). A bad id is an error.
fn chat_message(m: messaging::ChatMessage) -> Result<Option<ChatMessage>, IdError> {
    let (channel_id, message_id, author_id) = (id(&m.channel_id)?, id(&m.id)?, id(&m.author_id)?);
    let kind = match m.kind() {
        _ if m.unreadable => MessageKind::Unreadable,
        // A reply shows as its text until the client has the quote chip
        // (7.2's client side); nothing is dropped meanwhile.
        messaging::MessageKind::Default | messaging::MessageKind::Reply => match m.body {
            Some(body) => MessageKind::Text(body.text),
            None => return Ok(None),
        },
        messaging::MessageKind::System => match m.system.and_then(|s| s.event) {
            Some(messaging::system_event::Event::Joined(_)) => MessageKind::Joined,
            // "pinned a message" (7.5): shown once the client has pins.
            Some(messaging::system_event::Event::Pinned(_)) | None => return Ok(None),
        },
        messaging::MessageKind::Unspecified => return Ok(None),
    };
    Ok(Some(ChatMessage {
        channel_id,
        id: message_id,
        seq: m.seq,
        author_id,
        kind,
        created_at_ms: m.created_at_ms,
    }))
}

/// The messages of a page this build can show, or the first bad id.
fn chat_messages(list: Vec<messaging::ChatMessage>) -> Result<Vec<ChatMessage>, IdError> {
    Ok(all(list, chat_message)?.into_iter().flatten().collect())
}

/// A channel head as the app keeps it.
fn channel_head(h: messaging::ChannelHeadAdvanced) -> Result<ChannelHead, IdError> {
    Ok(ChannelHead {
        workspace_id: maybe_id(&h.workspace_id)?,
        channel_id: id(&h.channel_id)?,
        last_seq: h.last_seq,
        last_message_seq: h.last_message_seq,
        last_message_id: maybe_id(&h.last_message_id)?,
        last_message_at_ms: h.last_message_at_ms,
    })
}

/// A profile as the app keeps it.
fn profile(p: profiles::Profile) -> Result<Profile, IdError> {
    Ok(Profile {
        id: id(&p.principal_id)?,
        username: p.username,
        display_name: p.display_name,
    })
}

/// The app's answer to `command` from the server's. One that carries a
/// bad id (not 16 bytes, or nil) isn't understood, whole: an id is never
/// guessed or left out; the log says which answer, and why.
fn result(command: &Command, answer: Option<reply::Result>) -> Result<Reply, BackendError> {
    match answer {
        Some(reply::Result::Ok(any)) => answered(command, &any).map_err(|e| match e {
            Unread::Answer(e) => e,
            Unread::Id(e) => {
                warn(&format!("an answer ({}) with a bad id: {e}", any.type_url));
                not_understood()
            }
        }),
        Some(reply::Result::Error(e)) => Err(BackendError::Api(crate::wire_error::api_error(e))),
        None => Err(not_understood()),
    }
}

/// Why a yes from the server wasn't read.
enum Unread {
    /// Not the answer `command` takes, or undecodable.
    Answer(BackendError),
    /// It carries a bad id.
    Id(IdError),
}

impl From<BackendError> for Unread {
    fn from(e: BackendError) -> Self {
        Self::Answer(e)
    }
}

impl From<IdError> for Unread {
    fn from(e: IdError) -> Self {
        Self::Id(e)
    }
}

/// The server's yes to `command`, read.
fn answered(command: &Command, any: &Any) -> Result<Reply, Unread> {
    match command {
        Command::Ping => Ok(Reply::Pong),
        // Posting arrives with its slice (6.x); until then the server
        // never says yes.
        Command::Post { .. } => Err(not_understood().into()),
        Command::FetchSessions => {
            let list = (any.type_url == sessions::SESSION_LIST_TYPE)
                .then(|| sessions::SessionList::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Sessions(all(list.sessions, device_session)?))
        }
        Command::RevokeSessions(_) => {
            let done = (any.type_url == sessions::SESSIONS_REVOKED_TYPE)
                .then(|| sessions::SessionsRevoked::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::SessionsRevoked(done.revoked))
        }
        Command::FetchMyWorkspaces => {
            let mine = (any.type_url == directory::MY_WORKSPACES_TYPE)
                .then(|| directory::MyWorkspaces::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            // No policy: the server didn't say, so nobody may.
            let policy = mine.policy.unwrap_or_default();
            Ok(Reply::MyWorkspaces {
                policy: WorkspacePolicy {
                    admins_only: policy.workspace_creation()
                        != directory::WorkspaceCreation::Everyone,
                    may_create: policy.may_create_workspaces,
                },
                workspaces: all(mine.workspaces, workspace)?,
            })
        }
        Command::CreateWorkspace { .. } => {
            let made = (any.type_url == directory::WORKSPACE_TYPE)
                .then(|| directory::Workspace::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::WorkspaceCreated(workspace(made)?))
        }
        Command::CreateInvite { .. } | Command::RevokeInvite { .. } => {
            let one = (any.type_url == directory::INVITE_TYPE)
                .then(|| directory::Invite::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Invite(invite(one)?))
        }
        Command::FetchInvites { .. } => {
            let list = (any.type_url == directory::INVITES_TYPE)
                .then(|| directory::Invites::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Invites(all(list.invites, invite)?))
        }
        Command::AcceptInvite { .. } => {
            let joined = (any.type_url == directory::WORKSPACE_TYPE)
                .then(|| directory::Workspace::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Joined(workspace(joined)?))
        }
        Command::FetchChannels { .. } => {
            let list = (any.type_url == conversation::CHANNELS_TYPE)
                .then(|| conversation::Channels::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Channels(workspace_channels(list)?))
        }
        Command::CreateChannel { .. } => {
            let made = (any.type_url == conversation::CHANNEL_TYPE)
                .then(|| conversation::Channel::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::ChannelCreated(channel(made)?))
        }
        Command::CreateCategory { .. } => {
            let made = (any.type_url == conversation::CATEGORY_TYPE)
                .then(|| conversation::Category::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::CategoryCreated(category(made)?))
        }
        Command::SubscribeChannels { .. } => {
            let done = (any.type_url == messaging::SUBSCRIBED_TYPE)
                .then(|| messaging::Subscribed::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Subscribed {
                channels: all(done.channel_ids, |b| id(&b))?,
                refused: all(done.refused, |b| id(&b))?,
            })
        }
        Command::SendMessage { .. } => {
            let sent = (any.type_url == messaging::MESSAGE_SENT_TYPE)
                .then(|| messaging::MessageSent::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::MessageSent {
                id: id(&sent.id)?,
                seq: sent.seq,
                created_at_ms: sent.created_at_ms,
            })
        }
        Command::FetchProfiles { .. } => {
            let list = (any.type_url == profiles::PROFILES_TYPE)
                .then(|| profiles::Profiles::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::Profiles(all(list.profiles, profile)?))
        }
        Command::FetchHistory { .. } => {
            let page = (any.type_url == messaging::HISTORY_TYPE)
                .then(|| messaging::History::decode(any.value.as_slice()).ok())
                .flatten()
                .ok_or_else(not_understood)?;
            Ok(Reply::History(History {
                messages: chat_messages(page.messages)?,
                more_before: page.more_before,
                more_after: page.more_after,
                last_seq: page.last_seq,
            }))
        }
    }
}

/// A pushed event the app knows; others (from a newer server) are
/// skipped, and so is one this build can't read (undecodable, or with a
/// bad id, which the log names): nothing waits on a push, so there is
/// nobody to tell.
fn pushed(kind: &str, payload: &[u8]) -> Option<Push> {
    push(kind, payload).unwrap_or_else(|e| {
        warn(&format!("a pushed {kind} with a bad id, skipped: {e}"));
        None
    })
}

/// [`pushed`]'s reading: `None` for one unknown or undecodable, the bad
/// id for one that carries it.
fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        sessions::SESSION_OPENED => sessions::SessionOpened::decode(payload)
            .ok()
            .and_then(|o| o.session)
            .map(device_session)
            .transpose()?
            .map(Push::SessionOpened),
        sessions::SESSION_REVOKED => match sessions::SessionRevoked::decode(payload) {
            Ok(gone) => Some(Push::SessionRevoked {
                id: id(&gone.session_id)?,
            }),
            Err(_) => None,
        },
        directory::WORKSPACE_CREATED => directory::WorkspaceCreated::decode(payload)
            .ok()
            .and_then(|c| c.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceCreated),
        directory::MEMBER_JOINED => directory::MemberJoined::decode(payload)
            .ok()
            .and_then(|j| j.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceJoined),
        conversation::CHANNEL_CREATED => conversation::ChannelCreated::decode(payload)
            .ok()
            .and_then(|c| c.channel)
            .map(channel)
            .transpose()?
            .map(Push::ChannelCreated),
        conversation::CATEGORY_CREATED => conversation::CategoryCreated::decode(payload)
            .ok()
            .and_then(|c| c.category)
            .map(category)
            .transpose()?
            .map(Push::CategoryCreated),
        messaging::MESSAGE_POSTED => messaging::MessagePosted::decode(payload)
            .ok()
            .and_then(|p| p.message)
            .map(chat_message)
            .transpose()?
            .flatten()
            .map(Push::MessagePosted),
        messaging::CHANNEL_HEAD_ADVANCED => messaging::ChannelHeadAdvanced::decode(payload)
            .ok()
            .map(channel_head)
            .transpose()?
            .map(Push::ChannelHeadAdvanced),
        _ => None,
    })
}

/// Says what this build couldn't read: which answer or event, and why;
/// never its contents.
fn warn(message: &str) {
    eprintln!("kizuna: {message}");
}

/// Full jitter: a random wait up to [`BACKOFF_BASE`] × 2^attempt, capped.
fn backoff(attempt: u32) -> Duration {
    let ceiling = BACKOFF_BASE
        .saturating_mul(1 << attempt.min(16))
        .min(BACKOFF_MAX);
    Duration::from_millis(fastrand::u64(0..=millis(ceiling)))
}

/// A random part of `after_ms`, so clients told together don't return
/// together.
fn spread(after_ms: u32) -> Duration {
    Duration::from_millis(fastrand::u64(0..=u64::from(after_ms)))
}

/// HTTP 429's `Retry-After` (seconds), plus up to a second of jitter.
fn retry_after(headers: &tungstenite::http::HeaderMap) -> Duration {
    let seconds = headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(1)
        .min(millis(BACKOFF_MAX) / 1000);
    Duration::from_secs(seconds) + Duration::from_millis(fastrand::u64(0..1000))
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

fn signed_out_reason(reason: kizuna_contract_envelope::SignedOutReason) -> SignedOutReason {
    use kizuna_contract_envelope::SignedOutReason as Wire;
    match reason {
        Wire::Expired => SignedOutReason::Expired,
        Wire::Revoked => SignedOutReason::Revoked,
        Wire::AccountDisabled => SignedOutReason::AccountDisabled,
        Wire::Unknown | Wire::Unspecified => SignedOutReason::Unknown,
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
#[path = "live_backend_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "live_backend_id_tests.rs"]
mod id_tests;
