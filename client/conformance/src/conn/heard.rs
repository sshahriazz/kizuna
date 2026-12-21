//! What a [`Conn`] heard: pushes, kept until a scenario takes them, and
//! how each connection's session started (O1): resumed, with the replay
//! that followed its welcome, up to where the connection said it ended
//! (`Event::Replayed`).

use kizuna_client_core::backend::{Push, SessionStart};

use super::{Conn, QUIET, WAIT};
use crate::check::Failure;

impl Conn {
    /// `push` came: kept, and part of the replay if one is on its way.
    pub(super) fn heard_push(&mut self, push: Push) {
        if let Some(replay) = &mut self.replaying {
            replay.push(push.clone());
        }
        self.heard.push(push);
    }

    /// A connection was welcomed to a session `start`ed so. A replay cut
    /// short by it never ended: it is not one.
    pub(super) fn welcomed(&mut self, start: SessionStart) {
        self.replaying = (start == SessionStart::Resumed).then(Vec::new);
        self.welcomes.push(start);
    }

    /// The connection says the replay is all in.
    pub(super) fn replayed(&mut self) {
        match self.replaying.take() {
            Some(replay) => self.replays.push(replay),
            None => self.stray_replayed = true,
        }
    }

    /// Waits for a push `pick` takes (one heard already, or one to come),
    /// and takes it; the rest stay.
    ///
    /// # Errors
    /// None within [`WAIT`].
    pub fn expect_push<T>(
        &mut self,
        what: &str,
        mut pick: impl FnMut(&Push) -> Option<T>,
    ) -> Result<T, Failure> {
        let until = self.deadline(WAIT);
        loop {
            self.pump();
            let found = self
                .heard
                .iter()
                .enumerate()
                .find_map(|(at, push)| pick(push).map(|t| (at, t)));
            if let Some((at, t)) = found {
                self.heard.remove(at);
                return Ok(t);
            }
            if self.now() >= until {
                return Err(Failure::new(format!(
                    "{}: never heard {what} (heard {:?})",
                    self.who, self.heard
                )));
            }
            self.step(until);
        }
    }

    /// Listens for [`QUIET`]: no push `unwanted` matches may arrive (or
    /// have arrived and not been taken).
    ///
    /// # Errors
    /// One did.
    pub fn expect_quiet(
        &mut self,
        what: &str,
        unwanted: impl Fn(&Push) -> bool,
    ) -> Result<(), Failure> {
        let until = self.deadline(QUIET);
        loop {
            self.pump();
            if let Some(push) = self.heard.iter().find(|p| unwanted(p)) {
                return Err(Failure::new(format!(
                    "{}: heard {what}, expected none: {push:?}",
                    self.who
                )));
            }
            if self.now() >= until {
                return Ok(());
            }
            self.step(until);
        }
    }

    /// Forgets every push heard so far.
    pub fn forget_pushes(&mut self) {
        self.pump();
        self.heard.clear();
    }

    /// How each connection's session started since last asked (O1:
    /// resumed, or new because it couldn't be).
    pub fn take_welcomes(&mut self) -> Vec<SessionStart> {
        self.pump();
        std::mem::take(&mut self.welcomes)
    }

    /// Waits for a resumed session's replay to end, and takes it: the
    /// pushes between its welcome and its end, oldest first.
    ///
    /// # Errors
    /// Not ended within [`WAIT`], or told with no replay on its way.
    pub fn expect_replayed(&mut self, what: &str) -> Result<Vec<Push>, Failure> {
        let until = self.deadline(WAIT);
        loop {
            self.pump();
            if let Some(broken) = self.broken() {
                return Err(broken);
            }
            if !self.replays.is_empty() {
                return Ok(self.replays.remove(0));
            }
            if self.now() >= until {
                return Err(Failure::new(format!(
                    "{}: never heard {what} (welcomes {:?})",
                    self.who, self.welcomes
                )));
            }
            self.step(until);
        }
    }

    /// The replays that ended since last asked.
    ///
    /// # Errors
    /// Told a replay ended with none on its way (or the connection can't
    /// go on).
    pub fn take_replays(&mut self) -> Result<Vec<Vec<Push>>, Failure> {
        self.pump();
        if let Some(broken) = self.broken() {
            return Err(broken);
        }
        Ok(std::mem::take(&mut self.replays))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use kizuna_client_core::backend::{
        Backend, Command, CommandId, Event, Moment, ServerInfo, SessionStart, Status,
    };

    use super::Conn;

    /// A backend that says `events` at the next poll, always connected.
    struct Saying(Vec<Event>);

    impl Backend for Saying {
        fn send(&mut self, _command: Command, _now: Moment) -> CommandId {
            1
        }

        fn resend(&mut self, _id: CommandId, _command: Command, _now: Moment) {}

        fn poll(&mut self, _now: Moment) -> Vec<Event> {
            std::mem::take(&mut self.0)
        }

        fn next_wake(&self) -> Option<Moment> {
            None
        }

        fn status(&self) -> Status {
            Status::Connected {
                rtt: Duration::ZERO,
            }
        }
    }

    fn welcome(start: SessionStart) -> Event {
        Event::Welcome(ServerInfo {
            server_version: "test".to_owned(),
            protocol: 0,
            min_client_version: "0.0.0".to_owned(),
            heartbeat_interval: Duration::from_secs(25),
            session_id: "test".to_owned(),
            principal_id: None,
            start,
            presence_kept: false,
        })
    }

    fn conn(events: Vec<Event>) -> Conn {
        Conn::simulated("me", Box::new(Saying(events)))
    }

    #[test]
    fn a_resumed_welcomes_replay_ends_once() {
        let mut c = conn(vec![welcome(SessionStart::Resumed), Event::Replayed]);
        assert_eq!(c.take_replays().map(|r| r.len()), Ok(1));
        assert_eq!(c.take_replays().map(|r| r.len()), Ok(0));
    }

    /// An end with no replay on its way fails the scenario, even when
    /// nothing waits after it.
    #[test]
    fn an_end_with_no_replay_on_its_way_fails() {
        for events in [
            vec![Event::Replayed],
            vec![welcome(SessionStart::New), Event::Replayed],
            vec![
                welcome(SessionStart::Resumed),
                Event::Replayed,
                Event::Replayed,
            ],
            // Cut short by the next welcome: that replay never ends.
            vec![
                welcome(SessionStart::Resumed),
                welcome(SessionStart::Resync),
                Event::Replayed,
            ],
        ] {
            assert!(conn(events.clone()).take_replays().is_err(), "{events:?}");
        }
    }
}
