//! Signing in and out: the session token the next `Hello` carries
//! ([`Connection::set_session`]).

use kizuna_client_core::time::Moment;

use super::{Connection, End, Output, Phase};

impl Connection {
    /// Connect as `token` from now on (`None`: signed out): an open
    /// connection, or one opening or waiting, starts again at once, the
    /// backoff starting over. A new token is another person's (or
    /// nobody's): the commands waiting or on their way were typed as the
    /// one before, so each is refused (`Refusal::NotConnected`, F-C17),
    /// never sent as the new one, and the last session isn't resumed.
    /// After [`Connection::stop`] it only keeps the token.
    pub fn set_session(&mut self, token: Option<String>, now: Moment) {
        if matches!(self.phase, Phase::Done) {
            self.session_token = token;
            return;
        }
        if self.session_token != token {
            self.forget_resume();
            self.refuse_unanswered();
        }
        self.session_token = token;
        match &self.phase {
            Phase::Opening { socket, .. } => {
                let socket = *socket;
                self.let_go(Output::Abandon(socket));
                self.end(End::Restart, now);
            }
            Phase::Open(session) => {
                let socket = session.socket();
                self.let_go(Output::Close(socket));
                self.end(End::Restart, now);
            }
            Phase::Waiting { .. } | Phase::Stopped => self.start_again(now),
            // Asleep: it connects as `token` once awake.
            Phase::Suspended | Phase::Done => {}
        }
    }
}
