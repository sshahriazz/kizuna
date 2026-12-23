//! The channel's tests: plain Rust, no window. An engine signed in as Ada
//! (you) runs on a scripted backend that records what the engine sends and
//! says only what a test queues ([`Chat`]): the newest page, pushes, the
//! answers to your sends. The wall clock is fixed ([`NOW_MS`]).

mod a11y;
mod actions;
mod budget;
mod dates;
mod delivery;
mod dividers;
mod grouping;
mod incremental;
mod rules;
mod unreported;
mod words;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, BackendError, ChannelHead, ChannelId, ChatMessage, Command, CommandId,
    ConversationReply, Event, History, MessageId, MessageKind, MessagingCommand, MessagingReply,
    Moment, PersonId, Profile, Push, Reply, Status, ThreadSummary,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{Engine, Intent, Mode, Notice, Outcome, ReadStateIntent};
use kizuna_client_store::LocalId;

use super::{
    Calendar, ChannelArgs, ChannelRow, ChannelView, ListUpdate, MessageRow, Minute, RowKey,
};
use crate::Window;
use crate::tests::{channel, id, list, ws};

/// The wall clock in every test: 2026-12-11 15:00 UTC, a Friday.
pub(super) const NOW_MS: i64 = 1_797_001_200_000;
/// Its day, counted from 1970-01-01 (UTC).
pub(super) const TODAY: i64 = 20_798;
/// Its midnight (UTC).
pub(super) const MIDNIGHT_MS: i64 = 1_796_947_200_000;
pub(super) const MINUTE: i64 = 60_000;
pub(super) const HOUR: i64 = 60 * MINUTE;

/// What the scripted backend saw and will say.
struct Seen {
    last_id: CommandId,
    sent: Vec<(CommandId, Command)>,
    events: VecDeque<Event>,
}

/// A backend that records what it is sent and says only what the test
/// queues (shared with the test). Always connected.
#[derive(Clone)]
pub(super) struct Script(Rc<RefCell<Seen>>);

impl Script {
    fn say(&self, event: Event) {
        self.0.borrow_mut().events.push_back(event);
    }

    /// The last command sent since asked that `pick` likes (the rest are
    /// dropped).
    fn last(&self, pick: impl Fn(&Command) -> bool) -> CommandId {
        let sent = std::mem::take(&mut self.0.borrow_mut().sent);
        sent.into_iter()
            .rev()
            .find_map(|(id, c)| pick(&c).then_some(id))
            .expect("the command was sent")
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
        Status::Connected {
            rtt: Duration::from_millis(10),
        }
    }
}

/// You.
pub(super) fn ada() -> PersonId {
    id("ada")
}

pub(super) fn mei() -> PersonId {
    id("mei")
}

pub(super) fn sam() -> PersonId {
    id("sam")
}

pub(super) fn general() -> ChannelId {
    id("general")
}

/// Message `seq`'s id.
pub(super) fn mid(seq: u64) -> MessageId {
    id(&format!("m{seq}"))
}

/// Message `seq` in #general by `author` at `at_ms`, saying `text`.
pub(super) fn msg(seq: u64, author: PersonId, at_ms: i64, text: &str) -> ChatMessage {
    ChatMessage::new(
        general(),
        mid(seq),
        seq,
        author,
        MessageKind::Text(text.into()),
        at_ms,
    )
}

/// Message `seq` of `kind` (a system message, a tombstone).
pub(super) fn event(seq: u64, author: PersonId, at_ms: i64, kind: MessageKind) -> ChatMessage {
    ChatMessage::new(general(), mid(seq), seq, author, kind, at_ms)
}

/// #general with `count` messages, `ago` apart, the last at `last_ms`, by
/// Mei and Sam in turn every `run` messages.
pub(super) fn many(count: u64, run: u64, ago: i64, last_ms: i64) -> Vec<ChatMessage> {
    (1..=count)
        .map(|seq| {
            let author = if (seq / run.max(1)).is_multiple_of(2) {
                mei()
            } else {
                sam()
            };
            let back = i64::try_from(count - seq).unwrap() * ago;
            msg(seq, author, last_ms - back, &format!("message {seq}"))
        })
        .collect()
}

/// #general's thread under message `root`: `replies`, the last at
/// `last_ms`, by `authors` (newest first).
pub(super) fn thread(
    root: u64,
    replies: u32,
    last_ms: i64,
    authors: Vec<PersonId>,
) -> ThreadSummary {
    ThreadSummary {
        thread: id(&format!("thread{root}")),
        channel: general(),
        root: mid(root),
        reply_count: replies,
        last_reply_at_ms: last_ms,
        recent_authors: authors,
        last_message_seq: u64::from(replies),
    }
}

/// An engine signed in as Ada, Mei and Sam known, #general open, with its
/// view.
pub(super) struct Chat {
    pub engine: Engine,
    pub script: Script,
    pub args: ChannelArgs,
    pub view: ChannelView,
    /// Hand the view the engine's `Notice::Sent` (a host that drops them:
    /// false).
    pub tells_sent: bool,
    tick: u64,
}

impl Chat {
    /// #general opened, in UTC; its newest page not answered yet.
    pub fn new() -> Self {
        Self::new_in(Calendar::default())
    }

    /// #general opened, its dates in `calendar`.
    pub fn new_in(calendar: Calendar) -> Self {
        let script = Script(Rc::new(RefCell::new(Seen {
            last_id: 0,
            sent: Vec::new(),
            events: VecDeque::new(),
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
        let mut engine = Engine::new(
            Box::new(script.clone()),
            Mode::Live {
                account: Some(account),
            },
        );
        engine.poll(Moment::ZERO);
        let args = ChannelArgs {
            channel: general(),
            workspace: None,
            window: Window::top(Window::MAX_ROWS),
            now: Minute::of_unix_ms(NOW_MS),
            calendar: Arc::new(calendar),
        };
        let view = ChannelView::new(&engine, args.clone());
        let mut chat = Self {
            engine,
            script,
            args,
            view,
            tells_sent: true,
            tick: 0,
        };
        chat.say(Push::ProfileUpdated(Profile::new(mei(), "mei", "Mei Chen")));
        chat.say(Push::ProfileUpdated(Profile::new(
            sam(),
            "sam",
            "Sam Okafor",
        )));
        chat.handle(Intent::OpenChannel { channel: general() });
        chat
    }

    /// #general with `messages` (the channel's first), refreshed.
    pub fn with(messages: Vec<ChatMessage>) -> Self {
        let mut chat = Self::new();
        chat.page(messages, false);
        chat.refresh();
        chat
    }

    /// The engine's clock now (it moves on a millisecond per poll).
    pub fn moment(&self) -> Moment {
        Moment::from_millis(self.tick)
    }

    /// Polls; hands the view its notices, as the host does.
    pub fn poll(&mut self) {
        self.tick += 1;
        let update = self.engine.poll(self.moment());
        for notice in &update.notices {
            if let Notice::Sent { local, id, .. } = notice
                && self.tells_sent
            {
                self.view.sent(*local, *id);
            }
        }
    }

    /// `intent`, then a poll.
    pub fn handle(&mut self, intent: Intent) -> Outcome {
        let outcome = self.engine.handle(intent, self.moment());
        self.poll();
        outcome
    }

    pub fn say(&mut self, push: Push) {
        self.script.say(Event::Pushed(push));
        self.poll();
    }

    pub fn reply(&mut self, id: CommandId, result: Result<Reply, BackendError>) {
        self.script.say(Event::Reply(id, result));
        self.poll();
    }

    /// The last page asked for.
    pub fn asked_page(&self) -> CommandId {
        self.script
            .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
    }

    /// Answers the last page asked for with `messages`, `threads` under
    /// them.
    pub fn page_with(
        &mut self,
        messages: Vec<ChatMessage>,
        more_before: bool,
        threads: Vec<ThreadSummary>,
    ) {
        let id = self.asked_page();
        let history = History {
            last_seq: messages.last().map_or(0, |m| m.seq),
            messages,
            more_before,
            more_after: false,
            quoted: Vec::new(),
            threads,
            saved: Vec::new(),
            followed: Vec::new(),
        };
        self.reply(id, Ok(Reply::Messaging(MessagingReply::History(history))));
    }

    pub fn page(&mut self, messages: Vec<ChatMessage>, more_before: bool) {
        self.page_with(messages, more_before, Vec::new());
    }

    /// Scrolled to the top: the page above, answered with `messages`.
    pub fn older(&mut self, messages: Vec<ChatMessage>, more_before: bool) {
        self.handle(Intent::LoadOlder { channel: general() });
        self.page(messages, more_before);
    }

    /// #general in workspace `team`, whose channel list says its name.
    pub fn named(&mut self) {
        self.handle(Intent::FetchChannels { workspace: ws() });
        let id = self.script.last(|c| matches!(c, Command::Conversation(_)));
        let channels = list(vec![], vec![channel("general", None, 0)]);
        self.reply(
            id,
            Ok(Reply::Conversation(ConversationReply::Channels(channels))),
        );
        self.args.workspace = Some(ws());
    }

    pub fn post(&mut self, m: ChatMessage) {
        self.say(Push::MessagePosted(Box::new(m), None));
    }

    /// Read up to `seq` here, the channel's newest at `head`, and the
    /// channel showing: the "New messages" divider is placed after `seq`.
    pub fn read_to(&mut self, seq: u64, head: u64) {
        let read = ReadStateIntent::MarkRead {
            channel: general(),
            seq,
        };
        self.handle(Intent::ReadState(read));
        self.say(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: None,
            channel_id: general(),
            last_seq: head,
            last_message_seq: head,
            last_message_id: Some(mid(head)),
            last_message_at_ms: NOW_MS,
            pin_count: 0,
        }));
        let viewing = ReadStateIntent::Viewing {
            channel: Some(general()),
        };
        self.handle(Intent::ReadState(viewing));
    }

    /// You send `text`: its local id and the command carrying it.
    pub fn send(&mut self, text: &str) -> (LocalId, CommandId) {
        let outcome = self.handle(Intent::SendMessage {
            workspace: ws(),
            channel: general(),
            text: text.into(),
            written_at_ms: NOW_MS,
        });
        let Outcome::Posted(local) = outcome else {
            panic!("not posted: {outcome:?}")
        };
        let id = self
            .script
            .last(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })));
        (local, id)
    }

    /// The server took your send `id` as message `seq`.
    pub fn sent(&mut self, id: CommandId, seq: u64) {
        let reply = MessagingReply::MessageSent {
            id: mid(seq),
            seq,
            created_at_ms: NOW_MS,
            channel: general(),
            next_post_at_ms: None,
        };
        self.reply(id, Ok(Reply::Messaging(reply)));
    }

    pub fn refresh(&mut self) -> ListUpdate {
        self.view.refresh(&self.engine, &self.args)
    }

    pub fn keys(&self) -> &[RowKey] {
        &self.view.model().keys
    }

    pub fn rows(&self) -> &[ChannelRow] {
        self.view.model().rows.as_slice()
    }

    /// The message rows in the window, in order.
    pub fn messages(&self) -> Vec<&MessageRow> {
        self.rows()
            .iter()
            .filter_map(|row| match row {
                ChannelRow::Message(m) => Some(&**m),
                _ => None,
            })
            .collect()
    }

    /// The message row known by `key`, in the window.
    pub fn row(&self, key: RowKey) -> &MessageRow {
        self.messages()
            .into_iter()
            .find(|m| m.key == key)
            .expect("the row is in the window")
    }

    /// Where `key`'s row is among the loaded ones.
    pub fn at(&self, key: RowKey) -> usize {
        self.view.model().position(key).expect("the row is loaded")
    }
}
