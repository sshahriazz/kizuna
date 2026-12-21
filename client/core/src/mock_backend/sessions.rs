//! Sessions kept for a resume (O1), as the server keeps them (slice 2.4:
//! `apps/kizuna/src/gateway/{registry,replay}.rs`). Opt-in
//! ([`MockBackend::with_session`]), so the sample and the tests written
//! before it see no welcome at all.
//!
//! Each connection is welcomed ([`Event::Welcome`], before `Connected`).
//! A dropped connection's session is kept, and so is what is pushed to it
//! meanwhile; the next connection resumes it ([`SessionStart::Resumed`]:
//! what was missed arrives right after the welcome, then
//! [`Event::Replayed`], at once if nothing was) unless the server
//! restarted, the drop was more than [`REPLAY_AGE`] ago, or more than
//! [`REPLAY_MAX`] events were missed. Then it is a new session
//! ([`SessionStart::Resync`]): what was missed is not sent and nothing is
//! subscribed; the app subscribes and asks again. The mock never loses
//! or reorders a push, so it sends no heads.

use std::time::Duration;

use super::MockBackend;
use crate::backend::{CommandId, Event, ServerInfo, SessionStart};
use crate::mock::ME_ID;
use crate::time::Moment;

/// The most events a dropped session keeps for a resume (the server's
/// `REPLAY_MAX`).
pub const REPLAY_MAX: usize = 2_000;

/// How long a dropped session is kept for a resume (the server's
/// `REPLAY_AGE`).
pub const REPLAY_AGE: Duration = Duration::from_secs(60);

/// The session the next connection may resume.
#[derive(Debug, Default)]
pub(super) struct Session {
    /// A connection was welcomed to it (the next one may resume it).
    welcomed: bool,
    /// When its connection dropped, while it waits for the next.
    dropped_at: Option<Moment>,
    /// The server restarted since: it is gone.
    lost: bool,
    /// Resumed: how many of the pushes kept for it are still to be
    /// replayed before [`Event::Replayed`]. They are the first that many
    /// waiting: later pushes queue behind them, and delivering keeps the
    /// order of those left.
    replaying: Option<usize>,
}

impl MockBackend {
    /// Keeps sessions for a resume, as the server does (see `sessions`):
    /// each connection is welcomed, the mock person signed in on it. One
    /// already connected counts as welcomed.
    #[must_use]
    pub fn with_session(mut self) -> Self {
        self.session = Some(Session {
            welcomed: self.status.is_connected(),
            ..Session::default()
        });
        self
    }

    /// Pushes reach the app now: always without sessions; with them, only
    /// while connected (meanwhile they wait for a resume).
    pub(super) fn delivers(&self) -> bool {
        self.session.is_none() || self.status.is_connected()
    }

    /// The connection dropped at `now`: true if its session is kept for a
    /// resume, with what is on its way to it.
    pub(super) fn detach(&mut self, now: Moment) -> bool {
        let Some(session) = &mut self.session else {
            return false;
        };
        session.dropped_at.get_or_insert(now);
        // A replay cut short never ends: the next welcome starts over.
        session.replaying = None;
        true
    }

    /// How many of the pushes waiting, at the front, are a resume's
    /// replay still on its way.
    pub(super) fn replay_left(&self) -> usize {
        self.session.as_ref().and_then(|s| s.replaying).unwrap_or(0)
    }

    /// `replayed` of the pushes kept for a resume reached the app (0: none
    /// now): once they all have, or at once if none were kept, the app
    /// hears [`Event::Replayed`]. Live pushes never count.
    pub(super) fn replayed(&mut self, replayed: usize) {
        let Some(session) = &mut self.session else {
            return;
        };
        if let Some(left) = session.replaying.filter(|_| self.status.is_connected()) {
            let left = left.saturating_sub(replayed);
            session.replaying = (left > 0).then_some(left);
            if left == 0 {
                self.events.push(Event::Replayed);
            }
        }
    }

    /// Tests: how many times command `id` reached the server (twice: its
    /// answer was lost with the connection and it came again, under its
    /// key).
    #[must_use]
    pub fn arrivals(&self, id: CommandId) -> u32 {
        self.arrivals.get(&id).copied().unwrap_or(0)
    }

    /// The server restarted: the session went with it.
    pub(super) fn lose_session(&mut self) {
        if let Some(session) = &mut self.session {
            session.lost = true;
        }
    }

    /// A connection is up at `now`: its welcome, resuming the session if
    /// the server could.
    pub(super) fn welcome(&mut self, now: Moment) {
        let Some(session) = &mut self.session else {
            return;
        };
        let start = if !session.welcomed {
            SessionStart::New
        } else if !session.lost
            && session
                .dropped_at
                .is_none_or(|at| now.saturating_duration_since(at) <= REPLAY_AGE)
            && self.pushes.len() <= REPLAY_MAX
        {
            SessionStart::Resumed
        } else {
            // Not replayed, and nothing subscribed: the app subscribes
            // and asks again for what it holds.
            self.pushes.clear();
            self.subscribed.clear();
            SessionStart::Resync
        };
        *session = Session {
            welcomed: true,
            replaying: (start == SessionStart::Resumed).then_some(self.pushes.len()),
            ..Session::default()
        };
        self.events.push(Event::Welcome(ServerInfo {
            server_version: "mock".to_owned(),
            protocol: 0,
            min_client_version: "0.0.0".to_owned(),
            heartbeat_interval: Duration::from_secs(25),
            session_id: "mock".to_owned(),
            principal_id: Some(ME_ID),
            start,
            // As a server that forgot: the app's choice goes again (the
            // mock keeps nothing apart from it).
            presence_kept: false,
        }));
    }
}
