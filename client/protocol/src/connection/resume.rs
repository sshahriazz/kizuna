//! Resuming a session, and the heartbeat's heads (slice 2.4, O1; docs/02
//! §9.2).
//!
//! - **Resume:** a signed-in `Welcome` carries a resume token (good once:
//!   every resume rotates it). The next `Hello` sends it back with the
//!   newest `Event.session_seq` that arrived, so after a blip the server
//!   resumes the detached session (`Welcome.resumed`: the events missed
//!   are replayed before anything else, and subscriptions stand) instead
//!   of starting a new one. The welcome names the replay's last seq
//!   (`Welcome.replay_last_seq`, 0: nothing missed); once it has arrived,
//!   or at once with nothing to replay, the app hears [`Event::Replayed`]:
//!   what follows is live. One it can't resume (too late, the events no
//!   longer kept, an unknown token) is a new session with
//!   `Welcome.resync`, whose seqs start over. The token is the person's:
//!   a new sign-in or a sign-out forgets it, and signed out there is none.
//! - **Heads:** the server's heartbeat names each subscribed channel's
//!   newest seq; they go to the app as [`Event::Heads`], which decides
//!   whether a channel missed something (events can arrive out of order,
//!   so a head ahead of what arrived is not yet a loss).

use std::fmt;

use kizuna_client_core::backend::{Event, SessionStart};
use kizuna_contract_envelope::{Frame, Heartbeat};

use super::Connection;
use crate::wire;

/// The session to resume. Secret: the token is never in a log.
#[derive(Default)]
pub(super) struct Resume {
    /// The last `Welcome`'s (empty: none, so nothing is asked).
    token: Vec<u8>,
    /// The newest `Event.session_seq` that arrived in this session.
    seen: u64,
    /// A resumed session's replay still on its way: the seq it ends at.
    replay_to: Option<u64>,
}

impl fmt::Debug for Resume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resume")
            .field("token", &!self.token.is_empty())
            .field("seen", &self.seen)
            .field("replay_to", &self.replay_to)
            .finish()
    }
}

impl Connection {
    /// The `Hello` for the socket now up: who this build is, the session
    /// token, and the session to resume, if any (only signed in).
    pub(super) fn hello(&self) -> Frame {
        match self.session_token.as_deref() {
            Some(token) => wire::hello_resuming(
                &self.client,
                Some(token),
                &self.resume.token,
                self.resume.seen,
            ),
            None => wire::hello(&self.client, None),
        }
    }

    /// The `Welcome`'s token, kept for the next `Hello`, and where its
    /// replay ends (`replay_last_seq`). A session that wasn't resumed is
    /// new, so its seqs start over and nothing is replayed.
    pub(super) fn keep_resume(&mut self, token: Vec<u8>, start: SessionStart, replay_last: u64) {
        let resumed = start == SessionStart::Resumed;
        if !resumed {
            self.resume.seen = 0;
        }
        self.resume.replay_to = resumed.then_some(replay_last);
        self.resume.token = if self.session_token.is_some() {
            token
        } else {
            Vec::new()
        };
    }

    /// An event numbered `seq` arrived (whether this build knows it or
    /// not: the server counted it).
    pub(super) fn heard_event(&mut self, seq: u64) {
        self.resume.seen = self.resume.seen.max(seq);
    }

    /// The replay has arrived up to `seq` (0: only the welcome): past its
    /// last seq, the app hears [`Event::Replayed`], once.
    pub(super) fn replayed_to(&mut self, seq: u64) {
        if self.resume.replay_to.is_some_and(|last| seq >= last) {
            self.resume.replay_to = None;
            self.emit(Event::Replayed);
        }
    }

    /// Another person, or nobody: the session can't be resumed.
    pub(super) fn forget_resume(&mut self) {
        self.resume = Resume::default();
    }

    /// The server's heartbeat: its heads go to the app (none: nothing to
    /// say). A head with a bad channel id is left out, and the log says.
    pub(super) fn heads(&mut self, beat: Heartbeat) {
        let (heads, bad) = wire::heads(beat);
        if let Some(e) = bad {
            self.warn(format!(
                "a heartbeat head with a bad channel id, skipped: {e}"
            ));
        }
        if !heads.is_empty() {
            self.emit(Event::Heads(heads));
        }
    }
}
