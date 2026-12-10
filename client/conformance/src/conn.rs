//! One connection a scenario talks through ([`Conn`]): a [`Backend`] and
//! its clock, simulated for the mock (time jumps to the mock's next wake)
//! or this computer's for a live connection (it sleeps between polls).
//! It sends a command and waits for that command's answer, keeps what is
//! pushed meanwhile for [`Conn::expect_push`], and waits out the server's
//! rate limits as the app does (the same command again, same id, after
//! the wait it was told).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use kizuna_client_core::backend::{
    AccessCommand, AccessReply, ApiError, Backend, BackendError, Command, CommandId,
    ConversationCommand, ConversationReply, DirectoryCommand, DirectoryReply, ErrorCode, Event,
    IdentityCommand, IdentityReply, MessagingCommand, MessagingReply, Moment, Push, Reply,
    SignedOutReason,
};

use crate::check::{Failure, is_refusal};

/// The longest a command's answer, a push or a connection is waited for.
pub const WAIT: Duration = Duration::from_secs(10);
/// How long [`Conn::expect_quiet`] listens.
pub const QUIET: Duration = Duration::from_millis(400);
/// A live connection's poll interval.
const STEP: Duration = Duration::from_millis(5);
/// Rate-limited this many times in a row, a command fails the scenario.
const RETRIES: u32 = 30;

/// What the server answered a command: a reply, or its refusal.
pub type Answer = Result<Reply, ApiError>;

/// Where a connection's time comes from.
#[derive(Debug, Clone, Copy)]
pub enum Clock {
    /// The mock's: moved on by the connection, to whenever the backend
    /// next has something.
    Simulated(Moment),
    /// This computer's, from when the connection was made.
    Real(Instant),
}

/// A connection a scenario talks through.
pub struct Conn {
    /// "me", "joiner03": for the report.
    who: String,
    backend: Box<dyn Backend>,
    clock: Clock,
    /// Answers not asked for yet.
    replies: Vec<(CommandId, Result<Reply, BackendError>)>,
    /// Pushes not taken yet, oldest first.
    heard: Vec<Push>,
    /// Run before each command: a live server's permissions written to
    /// SpiceDB (its relay), so what was done is what is checked next.
    settle: Option<Box<dyn FnMut()>>,
    signed_out: Option<SignedOutReason>,
    update_required: bool,
    /// The commands sent, by wire name.
    sent: BTreeSet<&'static str>,
}

impl Conn {
    /// A connection on a simulated clock, from [`Moment::ZERO`].
    #[must_use]
    pub fn simulated(who: &str, backend: Box<dyn Backend>) -> Self {
        Self::with_clock(who, backend, Clock::Simulated(Moment::ZERO))
    }

    /// A connection on this computer's clock.
    #[must_use]
    pub fn real(who: &str, backend: Box<dyn Backend>) -> Self {
        Self::with_clock(who, backend, Clock::Real(Instant::now()))
    }

    fn with_clock(who: &str, backend: Box<dyn Backend>, clock: Clock) -> Self {
        Self {
            who: who.to_owned(),
            backend,
            clock,
            replies: Vec::new(),
            heard: Vec::new(),
            settle: None,
            signed_out: None,
            update_required: false,
            sent: BTreeSet::new(),
        }
    }

    /// Runs `settle` before each command from now on.
    #[must_use]
    pub fn with_settle(mut self, settle: impl FnMut() + 'static) -> Self {
        self.settle = Some(Box::new(settle));
        self
    }

    #[must_use]
    pub fn who(&self) -> &str {
        &self.who
    }

    /// The commands sent so far, by wire name.
    #[must_use]
    pub fn sent(&self) -> &BTreeSet<&'static str> {
        &self.sent
    }

    /// Now, on this connection's clock.
    #[must_use]
    pub fn now(&self) -> Moment {
        match self.clock {
            Clock::Simulated(now) => now,
            Clock::Real(origin) => Moment::from_duration(origin.elapsed()),
        }
    }

    fn deadline(&self, within: Duration) -> Moment {
        self.now().saturating_add(within)
    }

    /// Time moves on, toward `until`: to the backend's next wake on a
    /// simulated clock; a short sleep on a real one.
    fn step(&mut self, until: Moment) {
        let wake = self.backend.next_wake();
        match &mut self.clock {
            Clock::Simulated(now) => {
                let target = wake.map_or(until, |at| at.min(until));
                *now = if target > *now {
                    target
                } else {
                    // Something due now was polled already: move on.
                    *now + Duration::from_millis(1)
                };
            }
            Clock::Real(_) => std::thread::sleep(STEP),
        }
    }

    /// Waits `wait`, on this connection's clock.
    fn sleep(&mut self, wait: Duration) {
        match &mut self.clock {
            Clock::Simulated(now) => *now = now.saturating_add(wait),
            Clock::Real(_) => std::thread::sleep(wait),
        }
    }

    /// Takes what happened: answers and pushes kept, the rest noted.
    fn pump(&mut self) {
        let now = self.now();
        for event in self.backend.poll(now) {
            match event {
                Event::Reply(id, result) => self.replies.push((id, result)),
                Event::Pushed(push) => self.heard.push(push),
                Event::SignedOut(reason) => self.signed_out = Some(reason),
                Event::UpdateRequired { .. } => self.update_required = true,
                // `Resync`: pushes left out (C11). The harness polls far
                // more often than the live backend's bound fills.
                Event::Status(_) | Event::Queued(_) | Event::Welcome(_) | Event::Resync => {}
            }
        }
    }

    /// Why the connection can't go on, if it can't.
    fn broken(&self) -> Option<Failure> {
        if let Some(reason) = self.signed_out {
            return Some(Failure::new(format!(
                "{}: signed out ({reason:?})",
                self.who
            )));
        }
        self.update_required
            .then(|| Failure::new(format!("{}: the server wants a newer app", self.who)))
    }

    /// Waits until the connection is up.
    ///
    /// # Errors
    /// Not up within [`WAIT`], or signed out.
    pub fn connect(&mut self) -> Result<(), Failure> {
        let until = self.deadline(WAIT);
        loop {
            self.pump();
            if let Some(broken) = self.broken() {
                return Err(broken);
            }
            if self.backend.status().is_connected() {
                return Ok(());
            }
            if self.now() >= until {
                return Err(Failure::new(format!(
                    "{}: not connected within {WAIT:?} ({:?})",
                    self.who,
                    self.backend.status()
                )));
            }
            self.step(until);
        }
    }

    /// Sends `command` and waits for its answer. The server saying no is an
    /// answer (`Ok(Err(why))`); going too fast, the same command goes again
    /// (same id) after the wait it was told.
    ///
    /// # Errors
    /// No answer within [`WAIT`], not sent, not understood, or signed out.
    pub fn ask(&mut self, command: impl Into<Command>) -> Result<Answer, Failure> {
        self.ask_with_id(command).map(|(_, answer)| answer)
    }

    /// As [`Conn::ask`], with the command's id (to send it again).
    ///
    /// # Errors
    /// As [`Conn::ask`].
    pub fn ask_with_id(
        &mut self,
        command: impl Into<Command>,
    ) -> Result<(CommandId, Answer), Failure> {
        let command = command.into();
        self.sent.insert(crate::command_name(&command));
        if let Some(settle) = &mut self.settle {
            settle();
        }
        let now = self.now();
        let id = self.backend.send(command.clone(), now);
        let answer = self.answer(id, &command)?;
        Ok((id, answer))
    }

    /// Sends command `id` again ([`Backend::resend`]: the same idempotency
    /// key) and waits for its answer.
    ///
    /// # Errors
    /// As [`Conn::ask`].
    pub fn ask_again(
        &mut self,
        id: CommandId,
        command: impl Into<Command>,
    ) -> Result<Answer, Failure> {
        let command = command.into();
        if let Some(settle) = &mut self.settle {
            settle();
        }
        let now = self.now();
        self.backend.resend(id, command.clone(), now);
        self.answer(id, &command)
    }

    fn answer(&mut self, id: CommandId, command: &Command) -> Result<Answer, Failure> {
        let mut tries = 0;
        loop {
            match self.wait_for(id, command)? {
                Ok(reply) => return Ok(Ok(reply)),
                Err(BackendError::Api(e))
                    if e.code == ErrorCode::RateLimited && tries < RETRIES =>
                {
                    tries += 1;
                    let wait = e.retry_after.unwrap_or(Duration::from_secs(1));
                    self.sleep(wait + Duration::from_millis(20));
                    let now = self.now();
                    self.backend.resend(id, command.clone(), now);
                }
                Err(BackendError::Api(e)) => return Ok(Err(e)),
                Err(other) => {
                    return Err(Failure::new(format!(
                        "{}: {command:?} wasn't answered: {other:?}",
                        self.who
                    )));
                }
            }
        }
    }

    fn wait_for(
        &mut self,
        id: CommandId,
        command: &Command,
    ) -> Result<Result<Reply, BackendError>, Failure> {
        let until = self.deadline(WAIT);
        loop {
            self.pump();
            if let Some(at) = self.replies.iter().position(|(got, _)| *got == id) {
                return Ok(self.replies.remove(at).1);
            }
            if let Some(broken) = self.broken() {
                return Err(broken);
            }
            if self.now() >= until {
                return Err(Failure::new(format!(
                    "{}: no answer to {command:?} within {WAIT:?}",
                    self.who
                )));
            }
            self.step(until);
        }
    }

    fn unexpected(&self, command: &Command, answer: &Answer) -> Failure {
        Failure::new(format!("{}: {command:?} answered {answer:?}", self.who))
    }

    /// `command`'s reply (pong).
    ///
    /// # Errors
    /// Refused, another reply, or as [`Conn::ask`].
    pub fn reply(&mut self, command: impl Into<Command>) -> Result<Reply, Failure> {
        let command = command.into();
        match self.ask(command.clone())? {
            Ok(reply) => Ok(reply),
            refused => Err(self.unexpected(&command, &refused)),
        }
    }

    /// Identity's reply to `command`.
    ///
    /// # Errors
    /// Refused, another context's reply, or as [`Conn::ask`].
    pub fn identity(&mut self, command: IdentityCommand) -> Result<IdentityReply, Failure> {
        let command = Command::from(command);
        match self.ask(command.clone())? {
            Ok(Reply::Identity(reply)) => Ok(reply),
            other => Err(self.unexpected(&command, &other)),
        }
    }

    /// The directory's reply to `command`.
    ///
    /// # Errors
    /// As [`Conn::identity`].
    pub fn directory(&mut self, command: DirectoryCommand) -> Result<DirectoryReply, Failure> {
        let command = Command::from(command);
        match self.ask(command.clone())? {
            Ok(Reply::Directory(reply)) => Ok(reply),
            other => Err(self.unexpected(&command, &other)),
        }
    }

    /// Conversation's reply to `command`.
    ///
    /// # Errors
    /// As [`Conn::identity`].
    pub fn conversation(
        &mut self,
        command: ConversationCommand,
    ) -> Result<ConversationReply, Failure> {
        let command = Command::from(command);
        match self.ask(command.clone())? {
            Ok(Reply::Conversation(reply)) => Ok(reply),
            other => Err(self.unexpected(&command, &other)),
        }
    }

    /// Messaging's reply to `command`.
    ///
    /// # Errors
    /// As [`Conn::identity`].
    pub fn messaging(&mut self, command: MessagingCommand) -> Result<MessagingReply, Failure> {
        let command = Command::from(command);
        match self.ask(command.clone())? {
            Ok(Reply::Messaging(reply)) => Ok(reply),
            other => Err(self.unexpected(&command, &other)),
        }
    }

    /// Access's reply to `command` (C20).
    ///
    /// # Errors
    /// As [`Conn::identity`].
    pub fn access(&mut self, command: AccessCommand) -> Result<AccessReply, Failure> {
        let command = Command::from(command);
        match self.ask(command.clone())? {
            Ok(Reply::Access(reply)) => Ok(reply),
            other => Err(self.unexpected(&command, &other)),
        }
    }

    /// The server's refusal of `command`.
    ///
    /// # Errors
    /// Done instead, or as [`Conn::ask`].
    pub fn refusal(&mut self, command: impl Into<Command>) -> Result<ApiError, Failure> {
        let command = command.into();
        match self.ask(command.clone())? {
            Err(e) => Ok(e),
            done => Err(self.unexpected(&command, &done)),
        }
    }

    /// `command` is refused with `code`, in exactly these words.
    ///
    /// # Errors
    /// Done, or refused otherwise, or as [`Conn::ask`].
    pub fn refused(
        &mut self,
        command: impl Into<Command>,
        code: ErrorCode,
        message: &str,
    ) -> Result<(), Failure> {
        let command = command.into();
        let e = self.refusal(command.clone())?;
        is_refusal(&e, code, message)
            .map_err(|f| Failure::new(format!("{}: {command:?}: {f}", self.who)))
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
}
