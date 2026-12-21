//! An open connection: the answer to `Hello`, then the session's frames
//! (replies, control, pushes) and its heartbeats and pings.

use std::collections::BTreeMap;
use std::time::Duration;

use kizuna_client_core::backend::{BackendError, Command, Event, Push, Reply, ServerInfo, Status};
use kizuna_client_core::time::Moment;
use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{Body, Control, Heartbeat, decode, frame};

use super::jitter::Jitter;
use super::{Connection, End, Output, PING_BIT, Phase, Socket};
use crate::wire::{self, Unread};

/// A beat this much past its time is late: the next is an interval from
/// now, not from when it was due (Tokio's `MissedTickBehavior::Delay`,
/// which the socket thread's interval used, has the same slack).
const LATE: Duration = Duration::from_millis(5);

/// The open connection's timing.
#[derive(Debug)]
pub(super) struct Session {
    socket: Socket,
    heartbeat: Duration,
    next_beat: Moment,
    last_heard: Moment,
    /// Pings on their way, by id: when each went.
    pings: BTreeMap<u64, Moment>,
    next_ping: u64,
    /// A network change's check (C5.2): its ping, and when it must be
    /// answered by.
    check: Option<(u64, Moment)>,
}

impl Session {
    pub(super) const fn socket(&self) -> Socket {
        self.socket
    }

    pub(super) const fn heartbeat(&self) -> Duration {
        self.heartbeat
    }

    pub(super) const fn next_beat(&self) -> Moment {
        self.next_beat
    }

    pub(super) const fn heard(&mut self, now: Moment) {
        self.last_heard = now;
    }

    /// A server silent this long is gone (2½ intervals).
    fn silence_limit(&self) -> Duration {
        self.heartbeat.saturating_mul(5) / 2
    }

    /// The next beat, or a check's deadline if sooner.
    pub(super) fn next_wake(&self) -> Moment {
        self.check
            .map_or(self.next_beat, |(_, by)| by.min(self.next_beat))
    }

    /// A check's ping went unanswered past its deadline: the connection is
    /// dead.
    pub(super) fn unchecked(&self, now: Moment) -> bool {
        self.check.is_some_and(|(_, by)| now >= by)
    }

    /// Starts a check answered by `by`: its ping's id, to write now.
    /// `None` while one runs (a burst of changes sends one ping).
    pub(super) fn start_check(&mut self, now: Moment, by: Moment) -> Option<u64> {
        if self.check.is_some() {
            return None;
        }
        self.next_ping = self.next_ping.wrapping_add(1) | PING_BIT;
        self.pings.insert(self.next_ping, now);
        self.check = Some((self.next_ping, by));
        Some(self.next_ping)
    }

    /// Ping `id` answered: when it went, if it was on its way (a check it
    /// was ends: the connection is alive).
    fn pong(&mut self, id: u64) -> Option<Moment> {
        if self.check.is_some_and(|(check, _)| check == id) {
            self.check = None;
        }
        self.pings.remove(&id)
    }
}

impl Connection {
    /// The server's answer to `Hello` (sent at `hello_at`) on `socket`.
    /// Anything but `Welcome` or a `Control` it acts on is a lost
    /// attempt.
    pub(super) fn answered(&mut self, socket: Socket, hello_at: Moment, bytes: &[u8], now: Moment) {
        let body = decode(bytes).ok().and_then(|f| f.body);
        let end = match body {
            Some(Body::Welcome(mut w)) => {
                let token = std::mem::take(&mut w.resume_token);
                let replay_last = w.replay_last_seq;
                match wire::server_info(w) {
                    Ok(info) => {
                        self.keep_resume(token, info.start, replay_last);
                        return self.welcomed(socket, info, now - hello_at, now);
                    }
                    Err(e) => {
                        self.warn(format!("a welcome with a bad principal id: {e}"));
                        End::Lost(None)
                    }
                }
            }
            Some(Body::Control(c)) => {
                control_end(c.action, &mut self.jitter).unwrap_or(End::Lost(None))
            }
            _ => End::Lost(None),
        };
        self.let_go(Output::Abandon(socket));
        self.end(end, now);
    }

    /// Welcomed: unanswered commands go again (same ids, same keys; those
    /// [`Connection::resend_only`] allows, the rest answered as stopped)
    /// with the outbox's, all in id order, and the heartbeats start. A resumed
    /// session's missed events come next (the server replays them before
    /// it reads a command), then [`Event::Replayed`] (at once if none); a
    /// command that ran meanwhile is answered from its key, once.
    fn welcomed(&mut self, socket: Socket, info: ServerInfo, rtt: Duration, now: Moment) {
        self.attempt = 0;
        let heartbeat = info.heartbeat_interval;
        self.emit(Event::Welcome(info));
        self.emit(Event::Status(Status::Connected { rtt }));
        self.replayed_to(0);
        self.refuse_unresendable();
        self.in_flight.append(&mut self.outbox);
        let pending: Vec<_> = self
            .in_flight
            .iter()
            .map(|(id, command)| self.command_frame(*id, command))
            .collect();
        for frame in &pending {
            self.write(socket, frame);
        }
        self.phase = Phase::Open(Session {
            socket,
            heartbeat,
            next_beat: now + heartbeat,
            last_heard: now,
            pings: BTreeMap::new(),
            next_ping: PING_BIT,
            check: None,
        });
    }

    /// A frame on the open connection.
    pub(super) fn on_frame(&mut self, bytes: &[u8], now: Moment) {
        let Phase::Open(session) = &mut self.phase else {
            return;
        };
        session.heard(now);
        let socket = session.socket;
        let Ok(received) = decode(bytes) else {
            self.let_go(Output::Close(socket));
            return self.end(End::Lost(None), now);
        };
        match received.body {
            Some(Body::Reply(answer)) if answer.req_id & PING_BIT != 0 => {
                if let Some(sent) = session.pong(answer.req_id) {
                    self.emit(Event::Status(Status::Connected { rtt: now - sent }));
                }
            }
            Some(Body::Reply(answer)) => {
                if let Some(command) = self.in_flight.remove(&answer.req_id) {
                    let result = self.result(&command, answer.result);
                    self.emit(Event::Reply(answer.req_id, result));
                }
            }
            // The server skipped events for this session: the app catches
            // up; the connection goes on.
            Some(Body::Control(Control {
                action: Some(control::Action::Resync(_)),
            })) => self.emit(Event::Resync),
            Some(Body::Control(c)) => {
                if let Some(end) = control_end(c.action, &mut self.jitter) {
                    self.let_go(Output::Close(socket));
                    self.end(end, now);
                }
            }
            Some(Body::Event(e)) => {
                self.heard_event(e.session_seq);
                if let Some(push) = self.pushed(&e.r#type, &e.payload) {
                    self.emit(Event::Pushed(push));
                }
                self.replayed_to(e.session_seq);
            }
            Some(Body::Heartbeat(beat)) => self.heads(beat),
            _ => {}
        }
    }

    /// A heartbeat is due: a server silent too long is gone; else a
    /// `Heartbeat` and a ping go.
    pub(super) fn beat(&mut self, now: Moment) {
        let Phase::Open(session) = &mut self.phase else {
            return;
        };
        let due = session.next_beat;
        session.next_beat = if now > due + LATE {
            now + session.heartbeat
        } else {
            due + session.heartbeat
        };
        let limit = session.silence_limit();
        let socket = session.socket;
        if now - session.last_heard >= limit {
            self.let_go(Output::Abandon(socket));
            return self.end(End::Lost(None), now);
        }
        session.next_ping = session.next_ping.wrapping_add(1) | PING_BIT;
        session.pings.retain(|_, sent| now - *sent < limit);
        session.pings.insert(session.next_ping, now);
        let ping = wire::command_frame(session.next_ping, None, &Command::Ping);
        self.write(socket, &frame(Body::Heartbeat(Heartbeat::default())));
        self.write(socket, &ping);
    }

    /// The app's answer to `command` from the server's (the protocol's
    /// reading). One that carries a bad id isn't understood, whole: an id
    /// is never guessed or left out; the log says which answer, and why.
    fn result(
        &mut self,
        command: &Command,
        answer: Option<reply::Result>,
    ) -> Result<Reply, BackendError> {
        wire::reply(command, answer).map_err(|unread| {
            if let Unread::BadId { type_url, error } = &unread {
                self.warn(format!("an answer ({type_url}) with a bad id: {error}"));
            }
            unread.into()
        })
    }

    /// A pushed event the app knows; others (from a newer server) are
    /// skipped, and so is one this build can't read (undecodable, or with
    /// a bad id, which the log names): nothing waits on a push, so there
    /// is nobody to tell.
    fn pushed(&mut self, kind: &str, payload: &[u8]) -> Option<Push> {
        wire::push(kind, payload).unwrap_or_else(|e| {
            self.warn(format!("a pushed {kind} with a bad id, skipped: {e}"));
            None
        })
    }
}

/// What a `Control` frame ends, if anything (`None`: nothing to end;
/// `Resync` ends nothing, the open connection passes it on, and
/// `RateLimited` isn't acted on yet).
fn control_end(action: Option<control::Action>, jitter: &mut Jitter) -> Option<End> {
    match action? {
        control::Action::Reconnect(r) => Some(End::Lost(Some(jitter.spread(r.after_ms)))),
        control::Action::UpdateRequired(u) => Some(End::UpdateRequired {
            min_client_version: u.min_client_version,
            release_url: u.release_url,
        }),
        control::Action::SignedOut(s) => Some(End::SignedOut(wire::signed_out_reason(s.reason()))),
        control::Action::Resync(_) | control::Action::RateLimited(_) => None,
    }
}
