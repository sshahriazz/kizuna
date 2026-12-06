//! One WebSocket session, as the desktop's live backend holds one: `Hello`
//! with the person's session token, `Welcome`, then
//! `messaging.subscribe_channels` (retried while the server's permissions
//! catch up with a fresh seed), heartbeats at the interval the server asked
//! for, and `messaging.send_message` whenever the run says so. Everything
//! heard is noted for the verdict ([`crate::ledger`]) by [`Live`].
//!
//! The pieces here (opening, a request, serving an open connection) are
//! shared with `soak`'s sessions, which come back when the connection
//! goes ([`crate::soak`]).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_contract_envelope::{
    Body, Command, Control, Device, Frame, Heartbeat, Hello, Reply, decode, encode, frame,
    v1::control, v1::reply,
};
use kizuna_contract_messaging::{self as messaging, Message as _};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

use crate::ledger::{Entry, Receipts};
use crate::live::{Live, Next};
use crate::shared::Shared;

pub type Socket = WebSocketStream<TcpStream>;

/// How long one request (hello, subscribe) may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Who this session is and what it listens to.
pub struct Plan {
    pub index: usize,
    /// Who this session is (its mentions name them, 7.4).
    pub principal: Uuid,
    pub token: String,
    /// (the run's channel number, its id).
    pub channels: Vec<(usize, Uuid)>,
}

/// Where the server is.
#[derive(Debug, Clone)]
pub struct Target {
    /// `ws://host:port/ws`.
    pub url: String,
    /// `host:port`.
    pub addr: String,
}

/// What the run asks a session to do.
#[derive(Debug, Clone, Copy)]
pub enum Cmd {
    /// Send message `message` in the run's channel `channel`, which has
    /// `subscribers` listeners.
    Send {
        message: u64,
        channel: usize,
        subscribers: u32,
    },
}

/// A session is ready (or isn't).
#[derive(Debug)]
pub enum Ready {
    Subscribed { index: usize },
    Failed { index: usize, why: String },
}

/// What a session saw, for the verdict.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Per channel, what it heard in arrival order.
    pub receipts: Vec<Receipts>,
    /// (channel, entry) for each of its sends the server acknowledged.
    pub acknowledged: Vec<(usize, Entry)>,
    /// Sends still unanswered when the session ended.
    pub unanswered: u64,
}

/// The run's side of a session: what to send, and when to stop. Sends
/// that come while the session is away (`soak`) wait in `queued`.
pub struct Inbox {
    pub commands: mpsc::Receiver<Cmd>,
    /// False once the run has nothing more to send.
    pub listening: bool,
    pub stop: watch::Receiver<bool>,
    pub queued: VecDeque<Cmd>,
}

impl Inbox {
    #[must_use]
    pub fn new(commands: mpsc::Receiver<Cmd>, stop: watch::Receiver<bool>) -> Self {
        Self {
            commands,
            listening: true,
            stop,
            queued: VecDeque::new(),
        }
    }

    /// Whether the run asked to stop.
    #[must_use]
    pub fn stopping(&self) -> bool {
        *self.stop.borrow()
    }

    /// Runs `work`, queueing sends meanwhile; `None` if the run stops first.
    pub async fn during<T>(&mut self, work: impl Future<Output = T>) -> Option<T> {
        if self.stopping() {
            return None;
        }
        tokio::pin!(work);
        loop {
            tokio::select! {
                done = &mut work => return Some(done),
                changed = self.stop.changed() => {
                    if changed.is_err() || *self.stop.borrow() {
                        return None;
                    }
                }
                cmd = self.commands.recv(), if self.listening => match cmd {
                    Some(cmd) => self.queued.push_back(cmd),
                    None => self.listening = false,
                },
            }
        }
    }
}

/// Why a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The run asked it to.
    Stopped,
    /// It was lost before the end: closed, reset, broken, silent, or the
    /// server said to go (`told`).
    Lost {
        why: String,
        told: Option<control::Action>,
    },
    /// Still open, but the server said events were left out
    /// (`Control.Resync`): fetch what changed, then serve again.
    Resync,
}

fn lost(why: impl Into<String>) -> Ended {
    Ended::Lost {
        why: why.into(),
        told: None,
    }
}

/// Runs one session until `stop` turns true (or the connection goes).
pub async fn run(
    plan: Plan,
    target: Target,
    shared: Arc<Shared>,
    subscribe_for: Duration,
    ready: mpsc::UnboundedSender<Ready>,
    commands: mpsc::Receiver<Cmd>,
    stop: watch::Receiver<bool>,
) -> Outcome {
    let index = plan.index;
    let Opened {
        mut ws, heartbeat, ..
    } = match open(
        &plan,
        &target,
        &shared,
        subscribe_for,
        None,
        &mut |_| Ok(()),
    )
    .await
    {
        Ok(open) => open,
        Err(e) => {
            shared.counters.failed.fetch_add(1, Ordering::Relaxed);
            let _ = ready.send(Ready::Failed {
                index,
                why: format!("{e:#}"),
            });
            return Outcome::default();
        }
    };
    shared.counters.subscribed.fetch_add(1, Ordering::Relaxed);
    let _ = ready.send(Ready::Subscribed { index });
    let mut live = Live::new(&plan, &shared, false);
    let mut inbox = Inbox::new(commands, stop);
    // `run` doesn't catch up: falling behind ends its session, counted
    // as a lost connection (what it then misses shows as lost).
    if serve(&mut ws, heartbeat, &mut live, &mut inbox, None).await == Ended::Resync {
        shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
    }
    live.finish()
}

/// Serves an open, subscribed connection: sends what the run asks (those
/// queued while away first), retries refused sends when due, heartbeats,
/// and hands what it hears to `live`, until the run stops or the
/// connection is lost (counted `dropped`). `silence`: how long nothing may
/// come from the server before the connection counts as lost (the server
/// heartbeats every interval); `None` waits for the socket to say so.
pub async fn serve(
    ws: &mut Socket,
    heartbeat: Duration,
    live: &mut Live<'_>,
    inbox: &mut Inbox,
    silence: Option<Duration>,
) -> Ended {
    let dropped = |live: &Live<'_>, why: &str| {
        live.shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
        lost(why)
    };
    while let Some(Cmd::Send {
        message,
        channel,
        subscribers,
    }) = inbox.queued.pop_front()
    {
        let Some(bytes) = live.send(message, channel, subscribers) else {
            continue;
        };
        if ws.send(Message::Binary(bytes.into())).await.is_err() {
            return dropped(live, "sending failed");
        }
    }
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + heartbeat, heartbeat);
    let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
    let mut last_heard = Instant::now();
    loop {
        let due = live.next_due();
        let wake = tokio::time::Instant::from_std(due.unwrap_or_else(Instant::now));
        tokio::select! {
            changed = inbox.stop.changed() => {
                if changed.is_err() || *inbox.stop.borrow() {
                    let _ = ws.close(None).await;
                    return Ended::Stopped;
                }
            }
            cmd = inbox.commands.recv(), if inbox.listening => match cmd {
                Some(Cmd::Send { message, channel, subscribers }) => {
                    let Some(bytes) = live.send(message, channel, subscribers) else { continue };
                    if ws.send(Message::Binary(bytes.into())).await.is_err() {
                        return dropped(live, "sending failed");
                    }
                }
                None => inbox.listening = false,
            },
            () = tokio::time::sleep_until(wake), if due.is_some() => {
                for bytes in live.due(Instant::now()) {
                    if ws.send(Message::Binary(bytes.into())).await.is_err() {
                        return dropped(live, "sending failed");
                    }
                }
            }
            _ = tick.tick() => {
                if silence.is_some_and(|s| last_heard.elapsed() > s) {
                    return dropped(live, "heartbeat silence");
                }
                if ws.send(Message::Binary(beat.clone().into())).await.is_err() {
                    return dropped(live, "heartbeat failed");
                }
            }
            incoming = ws.next() => {
                last_heard = Instant::now();
                let going = match incoming {
                    Some(Ok(Message::Binary(bytes))) => match decode(&bytes) {
                        Ok(f) => match live.frame(f) {
                            Next::Carry => None,
                            Next::Go(action) => Some(Ended::Lost {
                                why: format!("told to go: {action:?}"),
                                told: Some(action),
                            }),
                        },
                        Err(_) => None,
                    },
                    Some(Ok(Message::Close(c))) => Some(lost(format!("closed: {c:?}"))),
                    Some(Err(e)) => Some(lost(format!("{e}"))),
                    None => Some(lost("the connection ended")),
                    Some(Ok(_)) => None,
                };
                if let Some(ended) = going {
                    if inbox.stopping() {
                        return Ended::Stopped;
                    }
                    live.shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                    return ended;
                }
                if live.resumption.take_resync() {
                    return Ended::Resync;
                }
            }
        }
    }
}

/// A command frame's bytes, under a random idempotency key.
#[must_use]
pub fn command(req_id: u64, kind: &str, payload: Vec<u8>) -> Vec<u8> {
    keyed(req_id, kind, payload, fastrand_key())
}

/// A command frame's bytes, under idempotency key `key`.
#[must_use]
pub fn keyed(req_id: u64, kind: &str, payload: Vec<u8>, key: Vec<u8>) -> Vec<u8> {
    encode(&frame(Body::Command(Command {
        req_id,
        idempotency_key: key,
        r#type: kind.to_owned(),
        payload,
        ..Command::default()
    })))
}

/// 16 random bytes (a test's idempotency key; not a secret).
fn fastrand_key() -> Vec<u8> {
    (0..16).map(|_| fastrand::u8(..)).collect()
}

/// The server wouldn't take the hello.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// It answered with a control (`SignedOut`, `UpdateRequired`, or
    /// `Reconnect` when it can't check the token now).
    Told(Control),
    /// It took the hello, but not the session token.
    SignedOut,
    /// Later, while a request waited: it told the session to go.
    Gone(control::Action),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Told(c) => write!(f, "refused at hello: {c:?}"),
            Self::SignedOut => f.write_str("the server didn't take the session token (signed out)"),
            Self::Gone(a) => write!(f, "told to go: {a:?}"),
        }
    }
}

impl std::error::Error for Refused {}

/// An open connection.
pub struct Opened {
    pub ws: Socket,
    /// The heartbeat interval the server asked for.
    pub heartbeat: Duration,
    /// The server resumed the session asked for: what was missed follows
    /// the `Welcome` as events, and its subscriptions stand.
    pub resumed: bool,
    /// For the next `Hello`, to resume this session (2.4).
    pub resume_token: Vec<u8>,
}

/// Connects, says hello (resuming `resume`: a resume token and the last
/// session seq heard, if any) and, unless resumed, subscribes.
/// Frames other than the reply waited for go to `other` (`soak` hands them
/// to the session: events may come once a channel is subscribed).
pub async fn open(
    plan: &Plan,
    target: &Target,
    shared: &Shared,
    subscribe_for: Duration,
    resume: Option<(Vec<u8>, u64)>,
    other: &mut (dyn FnMut(Frame) -> Result<()> + Send),
) -> Result<Opened> {
    let tcp = TcpStream::connect(&target.addr)
        .await
        .context("connecting")?;
    // Small frames both ways: never wait to coalesce them.
    tcp.set_nodelay(true)?;
    let (mut ws, _) = tokio_tungstenite::client_async(target.url.as_str(), tcp)
        .await
        .context("WebSocket handshake")?;
    let hello = frame(Body::Hello(Hello {
        client_version: kizuna_build_info::RELEASE.to_owned(),
        device: Some(Device {
            platform: "loadgen".to_owned(),
            ..Device::default()
        }),
        session_token: plan.token.as_bytes().to_vec(),
        resume_token: resume.as_ref().map(|(t, _)| t.clone()).unwrap_or_default(),
        last_session_seq: resume.as_ref().map_or(0, |(_, seen)| *seen),
    }));
    ws.send(Message::Binary(encode(&hello).into())).await?;
    let welcome = loop {
        match next_frame(&mut ws).await?.body {
            Some(Body::Welcome(w)) => break w,
            Some(Body::Control(c)) => return Err(Refused::Told(c).into()),
            _ => {}
        }
    };
    if welcome.principal_id.is_empty() {
        return Err(Refused::SignedOut.into());
    }
    shared.counters.connected.fetch_add(1, Ordering::Relaxed);
    let heartbeat = Duration::from_millis(welcome.heartbeat_interval_ms.max(1_000).into());
    let opened = |ws| Opened {
        ws,
        heartbeat,
        resumed: welcome.resumed,
        resume_token: welcome.resume_token.clone(),
    };
    if welcome.resumed {
        return Ok(opened(ws));
    }

    // The seed's permissions reach SpiceDB through the server's relay
    // (polling every second): until then channels are refused. Ask again.
    let asked: Vec<Vec<u8>> = plan
        .channels
        .iter()
        .map(|(_, id)| id.as_bytes().to_vec())
        .collect();
    let deadline = Instant::now() + subscribe_for;
    let mut req_id = 0;
    loop {
        req_id += 1;
        let payload = messaging::SubscribeChannels {
            channel_ids: asked.clone(),
        }
        .encode_to_vec();
        let reply = request(
            &mut ws,
            req_id,
            command(req_id, messaging::SUBSCRIBE_CHANNELS, payload),
            other,
        )
        .await?;
        let wait = match reply.result {
            Some(reply::Result::Ok(any)) => {
                let s = messaging::Subscribed::decode(any.value.as_slice())?;
                if s.refused.is_empty() {
                    return Ok(opened(ws));
                }
                Duration::from_secs(1)
            }
            Some(reply::Result::Error(e)) => {
                Duration::from_millis(u64::from(e.retry_after_ms).max(1_000))
            }
            None => Duration::from_secs(1),
        };
        if Instant::now() + wait > deadline {
            bail!(
                "channels still refused after {subscribe_for:?} (is the server's authz relay running?)"
            );
        }
        tokio::time::sleep(wait).await;
    }
}

/// Sends `bytes` (a command numbered `req_id`) and waits for its reply,
/// handing anything else to `other`.
pub async fn request(
    ws: &mut Socket,
    req_id: u64,
    bytes: Vec<u8>,
    other: &mut (dyn FnMut(Frame) -> Result<()> + Send),
) -> Result<Reply> {
    ws.send(Message::Binary(bytes.into())).await?;
    loop {
        let f = next_frame(ws).await?;
        match f.body {
            Some(Body::Reply(r)) if r.req_id == req_id => return Ok(r),
            _ => other(f)?,
        }
    }
}

/// The next frame, within [`REQUEST_TIMEOUT`].
async fn next_frame(ws: &mut Socket) -> Result<Frame> {
    loop {
        let message = tokio::time::timeout(REQUEST_TIMEOUT, ws.next())
            .await
            .map_err(|_| anyhow!("no answer within {REQUEST_TIMEOUT:?}"))?
            .context("the server closed the connection")??;
        match message {
            Message::Binary(bytes) => return Ok(decode(&bytes)?),
            Message::Close(c) => bail!("the server closed the connection: {c:?}"),
            _ => {}
        }
    }
}
