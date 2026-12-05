//! One WebSocket session, as the desktop's live backend holds one: `Hello`
//! with the person's session token, `Welcome`, then
//! `messaging.subscribe_channels` (retried while the server's permissions
//! catch up with a fresh seed), heartbeats at the interval the server asked
//! for, and `messaging.send_message` whenever the run says so. Everything
//! heard is noted for the verdict ([`crate::ledger`]).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_contract_envelope::{
    Body, Command, Control, Device, ErrorCode, Frame, Heartbeat, Hello, Reply, decode, encode,
    frame, v1::control, v1::reply,
};
use kizuna_contract_messaging::{self as messaging, Message as _};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

use crate::ledger::{Entry, Receipts};
use crate::shared::Shared;

type Socket = WebSocketStream<TcpStream>;

/// How long one request (hello, subscribe) may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Who this session is and what it listens to.
pub struct Plan {
    pub index: usize,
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

/// Runs one session until `stop` turns true (or the connection goes).
pub async fn run(
    plan: Plan,
    target: Target,
    shared: Arc<Shared>,
    subscribe_for: Duration,
    ready: mpsc::UnboundedSender<Ready>,
    mut commands: mpsc::Receiver<Cmd>,
    mut stop: watch::Receiver<bool>,
) -> Outcome {
    let index = plan.index;
    let (mut ws, heartbeat) = match open(&plan, &target, &shared, subscribe_for).await {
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

    let mut live = Live::new(&plan, &shared);
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + heartbeat, heartbeat);
    let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
    let mut next_req = 1_000_u64;
    let mut listening = true;
    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    let _ = ws.close(None).await;
                    break;
                }
            }
            cmd = commands.recv(), if listening => match cmd {
                Some(Cmd::Send { message, channel, subscribers }) => {
                    next_req += 1;
                    let Some(&id) = live.ids.get(&channel) else { continue };
                    let payload = messaging::SendMessage {
                        channel_id: id.as_bytes().to_vec(),
                        body: Some(messaging::Body { text: shared.body(message) }),
                    };
                    let bytes = command(next_req, messaging::SEND_MESSAGE, payload.encode_to_vec());
                    live.pending.insert(next_req, (message, channel, Instant::now()));
                    shared.sending(message, subscribers);
                    if ws.send(Message::Binary(bytes.into())).await.is_err() {
                        shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
                None => listening = false,
            },
            _ = tick.tick() => {
                if ws.send(Message::Binary(beat.clone().into())).await.is_err() {
                    shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                    break;
                }
            }
            incoming = ws.next() => {
                let going = match incoming {
                    Some(Ok(Message::Binary(bytes))) => match decode(&bytes) {
                        Ok(f) => live.frame(f),
                        Err(_) => false,
                    },
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => true,
                    Some(Ok(_)) => false,
                };
                if going {
                    if !*stop.borrow() {
                        shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    break;
                }
            }
        }
    }
    live.finish()
}

/// What a live session keeps.
struct Live<'a> {
    index: usize,
    shared: &'a Shared,
    /// Channel id → the run's channel number, and back.
    numbers: HashMap<Uuid, usize>,
    ids: HashMap<usize, Uuid>,
    heard: HashMap<usize, Vec<Entry>>,
    /// Sends awaiting their reply: req_id → (message, channel, when).
    pending: HashMap<u64, (u64, usize, Instant)>,
    acknowledged: Vec<(usize, Entry)>,
}

impl<'a> Live<'a> {
    fn new(plan: &Plan, shared: &'a Shared) -> Self {
        Self {
            index: plan.index,
            shared,
            numbers: plan.channels.iter().map(|(n, id)| (*id, *n)).collect(),
            ids: plan.channels.iter().copied().collect(),
            heard: HashMap::new(),
            pending: HashMap::new(),
            acknowledged: Vec::new(),
        }
    }

    /// Handles a frame; true when the session must end.
    fn frame(&mut self, f: Frame) -> bool {
        match f.body {
            Some(Body::Event(event)) => {
                if event.r#type == messaging::MESSAGE_POSTED {
                    self.posted(&event.payload);
                } else if event.r#type == messaging::CHANNEL_HEAD_ADVANCED {
                    self.shared.counters.heads.fetch_add(1, Ordering::Relaxed);
                }
                false
            }
            Some(Body::Reply(r)) => {
                self.replied(r);
                false
            }
            Some(Body::Control(Control {
                action: Some(action),
            })) => !matches!(action, control::Action::RateLimited(_)),
            _ => false,
        }
    }

    fn posted(&mut self, payload: &[u8]) {
        let Some(m) = messaging::MessagePosted::decode(payload)
            .ok()
            .and_then(|p| p.message)
        else {
            return;
        };
        let Some(n) = m
            .body
            .as_ref()
            .and_then(|b| self.shared.message_of(&b.text))
        else {
            return;
        };
        let Some(&channel) = Uuid::from_slice(&m.channel_id)
            .ok()
            .and_then(|id| self.numbers.get(&id))
        else {
            return;
        };
        self.shared.heard(self.index, n);
        self.heard.entry(channel).or_default().push(Entry {
            seq: m.seq,
            message: n,
        });
    }

    fn replied(&mut self, r: Reply) {
        let Some((message, channel, sent)) = self.pending.remove(&r.req_id) else {
            return;
        };
        match r.result {
            Some(reply::Result::Ok(any)) => {
                match messaging::MessageSent::decode(any.value.as_slice()) {
                    Ok(ok) => {
                        self.shared.ack.record(self.index, sent.elapsed());
                        self.shared
                            .counters
                            .acknowledged
                            .fetch_add(1, Ordering::Relaxed);
                        self.acknowledged.push((
                            channel,
                            Entry {
                                seq: ok.seq,
                                message,
                            },
                        ));
                    }
                    Err(_) => self.shared.refused("MALFORMED_REPLY"),
                }
            }
            Some(reply::Result::Error(e)) => {
                let code = ErrorCode::try_from(e.code).unwrap_or(ErrorCode::Unspecified);
                self.shared.refused(code.as_str_name());
            }
            None => self.shared.refused("EMPTY_REPLY"),
        }
    }

    fn finish(self) -> Outcome {
        Outcome {
            receipts: self
                .ids
                .keys()
                .map(|&channel| Receipts {
                    channel,
                    entries: self.heard.get(&channel).cloned().unwrap_or_default(),
                })
                .collect(),
            acknowledged: self.acknowledged,
            unanswered: self.pending.len() as u64,
        }
    }
}

/// A command frame's bytes.
fn command(req_id: u64, kind: &str, payload: Vec<u8>) -> Vec<u8> {
    encode(&frame(Body::Command(Command {
        req_id,
        idempotency_key: fastrand_key(),
        r#type: kind.to_owned(),
        payload,
        ..Command::default()
    })))
}

/// 16 random bytes (a test's idempotency key; not a secret).
fn fastrand_key() -> Vec<u8> {
    (0..16).map(|_| fastrand::u8(..)).collect()
}

/// Connects, says hello and subscribes; returns the socket and the
/// heartbeat interval.
async fn open(
    plan: &Plan,
    target: &Target,
    shared: &Shared,
    subscribe_for: Duration,
) -> Result<(Socket, Duration)> {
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
        ..Hello::default()
    }));
    ws.send(Message::Binary(encode(&hello).into())).await?;
    let welcome = loop {
        match next_frame(&mut ws).await?.body {
            Some(Body::Welcome(w)) => break w,
            Some(Body::Control(c)) => bail!("refused at hello: {c:?}"),
            _ => {}
        }
    };
    if welcome.principal_id.is_empty() {
        bail!("the server didn't take the session token (signed out)");
    }
    shared.counters.connected.fetch_add(1, Ordering::Relaxed);
    let heartbeat = Duration::from_millis(welcome.heartbeat_interval_ms.max(1_000).into());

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
        )
        .await?;
        let wait = match reply.result {
            Some(reply::Result::Ok(any)) => {
                let s = messaging::Subscribed::decode(any.value.as_slice())?;
                if s.refused.is_empty() {
                    return Ok((ws, heartbeat));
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
/// skipping anything else.
async fn request(ws: &mut Socket, req_id: u64, bytes: Vec<u8>) -> Result<Reply> {
    ws.send(Message::Binary(bytes.into())).await?;
    loop {
        if let Some(Body::Reply(r)) = next_frame(ws).await?.body
            && r.req_id == req_id
        {
            return Ok(r);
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
