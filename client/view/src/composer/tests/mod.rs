//! The composer's tests: plain Rust, no window. An engine signed in as Ada
//! (you) on a scripted backend that records what the engine sends and
//! says only what a test queues ([`Desk`]); #general in workspace `team`.

mod draft;
mod members;
mod mentions;
mod model;
mod newest;
mod schedule;
mod tiles;
mod wire;
mod words;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, BackendError, ChannelId, ChatMessage, Command, CommandId, ConversationReply, Event,
    History, MessageId, MessageKind, MessagingCommand, MessagingReply, Moment, PersonId, Profile,
    Push, Reply, Status,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{Engine, Intent, Mode as EngineMode, Outcome};

use super::{ComposerArgs, ComposerModel, Mode};
use crate::tests::{channel, id, list, ws};
use crate::{Memo, ViewModel};

/// The wall clock in every test (Unix ms).
pub(super) const NOW_MS: i64 = 1_797_001_200_000;

struct Seen {
    last_id: CommandId,
    sent: Vec<(CommandId, Command)>,
    events: VecDeque<Event>,
    status: Status,
}

/// A backend that records what it is sent and says only what the test
/// queues.
#[derive(Clone)]
pub(super) struct Script(Rc<RefCell<Seen>>);

impl Script {
    /// The last command sent that `pick` likes (every one sent is kept).
    pub fn last(&self, pick: impl Fn(&Command) -> bool) -> Option<(CommandId, Command)> {
        self.0
            .borrow()
            .sent
            .iter()
            .rev()
            .find(|(_, c)| pick(c))
            .cloned()
    }
}

impl Backend for Script {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let mut seen = self.0.borrow_mut();
        seen.last_id += 1;
        let id = seen.last_id;
        seen.sent.push((id, command));
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, _now: Moment) {
        self.0.borrow_mut().sent.push((id, command));
    }

    fn poll(&mut self, _now: Moment) -> Vec<Event> {
        self.0.borrow_mut().events.drain(..).collect()
    }

    fn next_wake(&self) -> Option<Moment> {
        None
    }

    fn status(&self) -> Status {
        self.0.borrow().status
    }
}

pub(super) fn ada() -> PersonId {
    id("ada")
}

pub(super) fn mei() -> PersonId {
    id("mei")
}

pub(super) fn general() -> ChannelId {
    id("general")
}

pub(super) fn mid(seq: u64) -> MessageId {
    id(&format!("m{seq}"))
}

/// Message `seq` of #general by `author`, saying `text`.
pub(super) fn msg(seq: u64, author: PersonId, text: &str) -> ChatMessage {
    let at = NOW_MS - 60_000 * i64::try_from(10 - seq.min(10)).unwrap_or(0);
    ChatMessage::new(
        general(),
        mid(seq),
        seq,
        author,
        MessageKind::Text(text.into()),
        at,
    )
}

/// Ada signed in, Mei known, #general listed (`can_post`) and open with
/// `messages`.
pub(super) struct Desk {
    pub engine: Engine,
    pub script: Script,
    pub args: ComposerArgs,
    tick: u64,
}

impl Desk {
    pub fn new(messages: Vec<ChatMessage>) -> Self {
        Self::with_channel(messages, true)
    }

    pub fn with_channel(messages: Vec<ChatMessage>, can_post: bool) -> Self {
        let script = Script(Rc::new(RefCell::new(Seen {
            last_id: 0,
            sent: Vec::new(),
            events: VecDeque::new(),
            status: Status::Connected {
                rtt: Duration::from_millis(10),
            },
        })));
        let account = StoredSession {
            token: "secret".into(),
            session_id: "session".into(),
            device_id: "device".into(),
            principal: Principal {
                id: ada().to_string(),
                username: "ada".into(),
                display_name: "Ada".into(),
                username_confirmed: true,
            },
        };
        let engine = Engine::new(
            Box::new(script.clone()),
            EngineMode::Live {
                account: Some(account),
            },
        );
        let mut desk = Self {
            engine,
            script,
            args: ComposerArgs {
                workspace: Some(ws()),
                channel: general(),
                mode: Mode::Write,
                edit_in: None,
                reply_author: None,
                now: Moment::ZERO,
            },
            tick: 0,
        };
        desk.poll();
        desk.say(Push::ProfileUpdated(Profile::new(mei(), "mei", "Mei Chen")));
        desk.handle(Intent::FetchChannels { workspace: ws() });
        let (asked, _) = desk
            .script
            .last(|c| matches!(c, Command::Conversation(_)))
            .expect("the channels were asked for");
        let mut listed = channel("general", None, 0);
        listed.can_post = can_post;
        let channels = list(vec![], vec![listed]);
        desk.reply(
            asked,
            Ok(Reply::Conversation(ConversationReply::Channels(channels))),
        );
        desk.handle(Intent::OpenChannel { channel: general() });
        let (page, _) = desk
            .script
            .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
            .expect("the newest page was asked for");
        let history = History {
            last_seq: messages.last().map_or(0, |m| m.seq),
            messages,
            more_before: false,
            more_after: false,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        };
        desk.reply(page, Ok(Reply::Messaging(MessagingReply::History(history))));
        desk
    }

    /// The engine's clock now (a millisecond more per poll).
    pub fn moment(&self) -> Moment {
        Moment::from_millis(self.tick)
    }

    pub fn poll(&mut self) {
        self.tick += 1;
        self.engine.poll(self.moment());
    }

    pub fn handle(&mut self, intent: Intent) -> Outcome {
        let outcome = self.engine.handle(intent, self.moment());
        self.poll();
        outcome
    }

    pub fn say(&mut self, push: Push) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Pushed(push));
        self.poll();
    }

    pub fn reply(&mut self, id: CommandId, result: Result<Reply, BackendError>) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Reply(id, result));
        self.poll();
    }

    /// The connection is now `status`.
    pub fn status(&mut self, status: Status) {
        let mut seen = self.script.0.borrow_mut();
        seen.status = status;
        seen.events.push_back(Event::Status(status));
        drop(seen);
        self.poll();
    }

    /// The model for the arguments now.
    pub fn model(&self) -> ComposerModel {
        ComposerModel::build(&self.engine, &self.args)
    }

    pub fn memo(&self) -> Memo<ComposerModel> {
        Memo::new(&self.engine, self.args)
    }
}
