//! The connection thread: connect, say hello, run the session (outbox,
//! heartbeats, pings, replies, control, pushes), reconnect. The frames'
//! contents are `kizuna-client-protocol`'s; this is the I/O around them
//! (C10 turns it into a driver of a sans-IO `Connection`).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_client_protocol::wire;
use kizuna_contract_envelope::v1::control;
use kizuna_contract_envelope::{Body, Frame, Heartbeat, MAX_FRAME_BYTES, decode, encode, frame};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

use super::{
    CONNECT_TIMEOUT, End, Io, Out, PING_BIT, ToConn, Ws, backoff, pushed, result, retry_after,
    spread, warn,
};
use crate::gateway::{endpoint, hello, server_name, tls_config};
use kizuna_client_core::backend::{Command, CommandId, Event, ServerInfo, Status};

/// The connection thread's state.
pub(super) struct Conn {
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
    pub(super) fn new(
        url: String,
        client_version: String,
        session_token: Option<String>,
        rx: mpsc::UnboundedReceiver<ToConn>,
        out: Out,
    ) -> Self {
        Self {
            url,
            client_version,
            session_token,
            rx,
            out,
            outbox: VecDeque::new(),
            in_flight: BTreeMap::new(),
            key_prefix: fastrand::u64(..).to_be_bytes(),
        }
    }

    pub(super) async fn run(mut self) {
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
                    let ping = wire::command_frame(next_ping, None, &Command::Ping);
                    let pinged = sent.is_ok() && send(&mut ws, &ping).await.is_ok();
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
                                return End::SignedOut(wire::signed_out_reason(s.reason()));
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
        send(ws, &wire::command_frame(id, Some(key), command)).await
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
                let info = wire::server_info(w).map_err(|e| {
                    warn(&format!("a welcome with a bad principal id: {e}"));
                    End::Lost(None)
                })?;
                Ok((ws, info, rtt))
            }
            Some(Body::Control(c)) => Err(match c.action {
                Some(control::Action::UpdateRequired(u)) => End::UpdateRequired {
                    min_client_version: u.min_client_version,
                    release_url: u.release_url,
                },
                Some(control::Action::Reconnect(r)) => End::Lost(Some(spread(r.after_ms))),
                Some(control::Action::SignedOut(s)) => {
                    End::SignedOut(wire::signed_out_reason(s.reason()))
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
