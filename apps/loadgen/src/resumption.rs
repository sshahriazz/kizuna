//! What a session needs to come back as itself (slice 2.4; ADR 035): the
//! resume token of its last `Welcome` and the last `Event.session_seq` it
//! got, as the desktop keeps them. With both, the next `Hello` asks to
//! resume; the server replays what was missed or says to resync. Also
//! whether the server said, mid-session, that events were left out
//! (`Control.Resync`): the session fetches what changed without
//! reconnecting.

/// A session's resume state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Resumption {
    /// The last `Welcome.resume_token` (empty: not resumable).
    token: Vec<u8>,
    /// The last `Event.session_seq` heard on this server session.
    seen: u64,
    /// `Control.Resync` came and hasn't been acted on.
    resync: bool,
}

impl Resumption {
    /// An event numbered `session_seq` was heard.
    pub fn heard(&mut self, session_seq: u64) {
        self.seen = self.seen.max(session_seq);
    }

    /// What the next `Hello` carries: (resume token, last session seq),
    /// or `None` with nothing to resume.
    #[must_use]
    pub fn hello(&self) -> Option<(Vec<u8>, u64)> {
        (!self.token.is_empty()).then(|| (self.token.clone(), self.seen))
    }

    /// The `Welcome`: its token for next time; a session that wasn't
    /// resumed is a new one, numbered from 1 again.
    pub fn welcomed(&mut self, resumed: bool, token: Vec<u8>) {
        self.token = token;
        if !resumed {
            self.seen = 0;
        }
    }

    /// The server said events were left out.
    pub fn told_to_resync(&mut self) {
        self.resync = true;
    }

    /// Whether a resync is due (and it is no longer).
    pub fn take_resync(&mut self) -> bool {
        std::mem::take(&mut self.resync)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_resumes_from_the_last_event_it_heard() {
        let mut r = Resumption::default();
        assert_eq!(r.hello(), None, "nothing to resume before a Welcome");
        r.welcomed(false, vec![1; 32]);
        for seq in [1, 2, 3] {
            r.heard(seq);
        }
        assert_eq!(r.hello(), Some((vec![1; 32], 3)));
        // Resumed: a fresh token, numbering goes on.
        r.welcomed(true, vec![2; 32]);
        r.heard(4);
        assert_eq!(r.hello(), Some((vec![2; 32], 4)));
        // Not resumed: a new session, from 1 again.
        r.welcomed(false, vec![3; 32]);
        assert_eq!(r.hello(), Some((vec![3; 32], 0)));
        r.welcomed(false, Vec::new());
        assert_eq!(r.hello(), None, "signed out: not resumable");
    }

    #[test]
    fn a_resync_is_taken_once() {
        let mut r = Resumption::default();
        assert!(!r.take_resync());
        r.told_to_resync();
        assert!(r.take_resync());
        assert!(!r.take_resync());
    }
}
