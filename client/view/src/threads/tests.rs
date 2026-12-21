//! The threads models' tests: plain Rust, no window. An engine signed in
//! as Ada (you) runs on a scripted backend that records what it sends and
//! says only what a test queues; the wall clock is fixed ([`NOW_MS`]).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, ChannelHead, ChannelId, ChatMessage, Command, CommandId, ConversationCommand,
    ConversationReply, Event, FollowedThread, FollowedThreads, History, LastMessage, MessageId,
    MessageKind, MessagingCommand, MessagingReply, Moment, PersonId, Profile, Push, Reply, Status,
    Thread, ThreadSummary,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{ConversationIntent, Engine, Intent, Mode, Outcome, Topic};

use super::{
    InboxArgs, InboxModel, InboxState, PanelArgs, PanelModel, RootModel, ThreadRef, words,
};
use crate::channel::{Calendar, ChannelRow, Content, Minute};
use crate::tests::{channel, id, list, ws};
use crate::{Memo, Refresh, ViewModel, Window};

/// The wall clock: 2026-12-11 15:00 UTC.
const NOW_MS: i64 = 1_797_001_200_000;
const MINUTE: i64 = 60_000;

/// What the scripted backend saw and will say.
struct Seen {
    last_id: CommandId,
    sent: Vec<(CommandId, Command)>,
    events: VecDeque<Event>,
}

/// Records what it is sent; says what the test queues. Always connected.
#[derive(Clone)]
struct Script(Rc<RefCell<Seen>>);

impl Script {
    /// The last command sent since asked that `pick` likes.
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

fn ada() -> PersonId {
    id("ada")
}

fn mei() -> PersonId {
    id("mei")
}

fn general() -> ChannelId {
    id("general")
}

fn root_id(name: &str) -> MessageId {
    id(&format!("root-{name}"))
}

/// An engine signed in as Ada, Mei known, #general named in `team`.
struct World {
    engine: Engine,
    script: Script,
    tick: u64,
}

impl World {
    fn new() -> Self {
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
        let engine = Engine::new(
            Box::new(script.clone()),
            Mode::Live {
                account: Some(account),
            },
        );
        let mut world = Self {
            engine,
            script,
            tick: 0,
        };
        world.poll();
        world.say(Push::ProfileUpdated(Profile::new(mei(), "mei", "Mei Chen")));
        world.handle(Intent::FetchChannels { workspace: ws() });
        let fetch = world.script.last(|c| matches!(c, Command::Conversation(_)));
        let channels = list(vec![], vec![channel("general", None, 0)]);
        world.reply(
            fetch,
            Reply::Conversation(ConversationReply::Channels(channels)),
        );
        world
    }

    fn poll(&mut self) {
        self.tick += 1;
        self.engine.poll(Moment::from_millis(self.tick));
    }

    fn handle(&mut self, intent: Intent) -> Outcome {
        let outcome = self.engine.handle(intent, Moment::from_millis(self.tick));
        self.poll();
        outcome
    }

    fn say(&mut self, push: Push) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Pushed(push));
        self.poll();
    }

    fn reply(&mut self, id: CommandId, reply: Reply) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Reply(id, Ok(reply)));
        self.poll();
    }

    /// The inbox asked for (every workspace's) and answered with `rows`.
    fn inbox(&mut self, rows: Vec<FollowedThread>, more: bool) {
        self.handle(Intent::Conversation(
            ConversationIntent::FetchFollowedThreads {
                workspace: Some(ws()),
            },
        ));
        let fetch = self.script.last(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchFollowedThreads(_))
            )
        });
        let unread_count = u32::try_from(rows.iter().filter(|r| r.unread).count()).unwrap();
        let page = FollowedThreads {
            threads: rows,
            more,
            unread_count,
        };
        self.reply(
            fetch,
            Reply::Conversation(ConversationReply::FollowedThreads(page)),
        );
    }
}

fn thread(name: &str) -> Thread {
    Thread {
        id: id(name),
        channel: general(),
        root: Some(root_id(name)),
        workspace: Some(ws()),
        created_by: Some(mei()),
        created_at_ms: 1,
        following: true,
    }
}

/// `name`'s inbox row: Mei's root saying `text`, `replies` by Ada and Mei,
/// the last `ago_min` minutes ago; unread if `unread`.
fn row(name: &str, text: &str, replies: u32, ago_min: i64, unread: bool) -> FollowedThread {
    let at = NOW_MS - ago_min * MINUTE;
    FollowedThread {
        thread: thread(name),
        reply_count: replies,
        last_reply_at_ms: at,
        recent_authors: vec![ada(), mei()],
        last_message_seq: u64::from(replies),
        last_read_seq: if unread { 0 } else { u64::from(replies) },
        unread,
        activity_ms: at,
        root: Some(LastMessage {
            id: root_id(name),
            author: mei(),
            text: text.into(),
            created_at_ms: NOW_MS - 2 * 60 * MINUTE,
            unreadable: false,
        }),
    }
}

fn inbox_args() -> InboxArgs {
    InboxArgs {
        workspace: Some(ws()),
        window: Window::top(Window::MAX_ROWS),
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    }
}

fn open(name: &str) -> ThreadRef {
    ThreadRef::of(&thread(name))
}

fn panel_args(name: &str) -> PanelArgs {
    PanelArgs {
        open: open(name),
        post: None,
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    }
}

#[test]
fn the_inbox_shows_loading_then_its_cards_newest_first() {
    let mut w = World::new();
    let mut memo = Memo::<InboxModel>::new(&w.engine, inbox_args());
    assert_eq!(memo.model().state, InboxState::Loading, "not asked yet");
    w.inbox(
        vec![
            row(
                "plan",
                &format!("Much calmer. <@{}> can you check?", mei()),
                12,
                3,
                true,
            ),
            row("lunch", "Lunch at noon", 1, 90, false),
        ],
        true,
    );
    assert_eq!(memo.refresh(&w.engine, &inbox_args()), Refresh::Changed);
    let m = memo.model();
    assert_eq!(m.state, InboxState::Ready);
    assert_eq!(
        (m.unread, m.unread_label.as_str()),
        (1, "1 with new replies")
    );
    assert!(m.more && !m.loading_more);
    assert!(m.mark_all, "a loaded card is unread");
    let cards = m.cards.as_slice();
    assert_eq!(cards.len(), 2);
    let plan = &cards[0];
    assert_eq!(plan.open, open("plan"));
    assert_eq!(plan.place, "#general");
    assert!(plan.unread);
    assert_eq!(
        plan.author.as_ref().map(|f| f.name.as_str()),
        Some("Mei Chen")
    );
    assert_eq!(plan.text, "Much calmer. @Mei Chen can you check?");
    assert_eq!(plan.summary, "12 replies · last 3 min ago");
    assert_eq!(plan.faces.len(), 2);
    assert_eq!(plan.faces[0].id, ada(), "newest first");
    assert_eq!(
        plan.key,
        "#general, Mei Chen: Much calmer. @Mei Chen can you check?"
    );
    assert_eq!(
        plan.a11y_label,
        "#general, Mei Chen: Much calmer. @Mei Chen can you check?, 12 replies, \
         last reply 3 minutes ago, unread"
    );
    assert_eq!(cards[1].summary, "1 reply · last 1 h ago");
    assert!(!cards[1].a11y_label.ends_with("unread"));
}

#[test]
fn the_first_page_asked_again_isnt_loading_more() {
    let mut w = World::new();
    w.inbox(vec![row("plan", "Plan", 2, 30, false)], true);
    let mut memo = Memo::<InboxModel>::new(&w.engine, inbox_args());
    w.handle(Intent::Conversation(
        ConversationIntent::FetchFollowedThreads {
            workspace: Some(ws()),
        },
    ));
    memo.refresh(&w.engine, &inbox_args());
    let m = memo.model();
    assert_eq!(m.state, InboxState::Ready, "the cards stay");
    assert!(!m.loading_more, "not the next page");
    w.handle(Intent::Conversation(
        ConversationIntent::FetchMoreFollowedThreads,
    ));
    memo.refresh(&w.engine, &inbox_args());
    assert!(
        !memo.model().loading_more,
        "the first page is still on its way: no next page asked"
    );
}

#[test]
fn the_inbox_follows_replies_and_reads() {
    let mut w = World::new();
    w.inbox(vec![row("plan", "Plan", 2, 30, false)], false);
    let mut memo = Memo::<InboxModel>::new(&w.engine, inbox_args());
    assert_eq!(memo.model().unread_label, words::ALL_CAUGHT_UP);
    assert!(!memo.model().mark_all, "nothing loaded to read");
    assert!(
        InboxModel::topics(&w.engine, &inbox_args()).contains(&Topic::Head(id("plan"))),
        "its head says new replies"
    );
    // A reply: the head moves, the card is unread.
    w.say(Push::ChannelHeadAdvanced(ChannelHead {
        workspace_id: Some(ws()),
        channel_id: id("plan"),
        last_seq: 3,
        last_message_seq: 3,
        last_message_id: None,
        last_message_at_ms: NOW_MS - MINUTE,
        pin_count: 0,
    }));
    assert_eq!(memo.refresh(&w.engine, &inbox_args()), Refresh::Changed);
    assert!(memo.model().cards.as_slice()[0].unread);
    assert_eq!(memo.model().unread, 1);
    // Mark all read.
    let mark = ConversationIntent::MarkFollowedThreadsRead;
    assert_eq!(w.handle(Intent::Conversation(mark)), Outcome::Done);
    assert_eq!(memo.refresh(&w.engine, &inbox_args()), Refresh::Changed);
    assert_eq!(memo.model().unread, 0);
    assert!(!memo.model().cards.as_slice()[0].unread);
}

#[test]
fn the_inbox_says_a_root_gone_and_an_empty_inbox() {
    let mut w = World::new();
    let mut gone = row("gone", "", 4, 10, false);
    gone.root = None;
    w.inbox(vec![gone], false);
    let model = InboxModel::build(&w.engine, &inbox_args());
    let card = &model.cards.as_slice()[0];
    assert!(card.author.is_none());
    assert_eq!(card.text, words::ROOT_DELETED);
    assert!(
        card.a11y_label
            .starts_with("#general, Original message deleted, 4 replies")
    );

    let mut empty = World::new();
    empty.inbox(Vec::new(), false);
    let model = InboxModel::build(&empty.engine, &inbox_args());
    assert_eq!(model.state, InboxState::Ready);
    assert_eq!(model.cards.total, 0);
    // Another workspace's inbox isn't this one's.
    let elsewhere = InboxArgs {
        workspace: Some(id("other")),
        ..inbox_args()
    };
    assert_eq!(
        InboxModel::build(&empty.engine, &elsewhere).state,
        InboxState::Loading
    );
}

#[test]
fn the_panel_shows_its_place_count_and_root() {
    let mut w = World::new();
    // Not loaded anywhere: only where it is (no count is better than a
    // wrong "0 replies"), and the root is asked for on its own.
    let model = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(model.place_line, "#general");
    assert_eq!(model.also_send.as_deref(), Some("Also send to #general"));
    assert_eq!(model.title, "Thread");
    assert_eq!(model.following, None, "not known: no toggle yet");
    let unknown = RootModel::build(&w.engine, &panel_args("plan"));
    assert!(unknown.root.is_none());
    assert_eq!(unknown.replies, None);
    assert_eq!(unknown.fetch, Some((general(), root_id("plan"))));

    // From the inbox: its root and count.
    w.inbox(vec![row("plan", "The plan", 12, 3, true)], false);
    let mut panel = Memo::<PanelModel>::new(&w.engine, panel_args("plan"));
    let mut root = Memo::<RootModel>::new(&w.engine, panel_args("plan"));
    assert_eq!(panel.model().place_line, "#general · 12 replies");
    assert_eq!(
        panel.model().following,
        Some(true),
        "the inbox lists followed threads"
    );
    assert_eq!(root.model().replies.as_deref(), Some("12 replies"));
    assert_eq!(root.model().fetch, None, "the inbox has it");
    let Some(ChannelRow::Message(row)) = &root.model().root else {
        panic!("the root, from the inbox")
    };
    assert_eq!(row.author.name, "Mei Chen");
    assert!(row.first_in_group && row.thread.is_none());
    assert!(matches!(row.content, Content::Form(_)));

    // #general loaded with the root and its summary: those win.
    w.handle(Intent::OpenChannel { channel: general() });
    let page = w
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })));
    let mut first = ChatMessage::new(
        general(),
        root_id("plan"),
        1,
        mei(),
        MessageKind::Text("The plan, edited".into()),
        NOW_MS - 60 * MINUTE,
    );
    first.thread = Some(id("plan"));
    let summary = ThreadSummary {
        thread: id("plan"),
        channel: general(),
        root: root_id("plan"),
        reply_count: 13,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![mei()],
        last_message_seq: 13,
    };
    let history = History {
        last_seq: 1,
        messages: vec![first],
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: vec![summary],
        saved: Vec::new(),
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
    assert_eq!(
        panel.refresh(&w.engine, &panel_args("plan")),
        Refresh::Changed
    );
    assert_eq!(panel.model().place_line, "#general · 13 replies");
    assert_eq!(
        root.refresh(&w.engine, &panel_args("plan")),
        Refresh::Changed
    );
    let Some(ChannelRow::Message(row)) = &root.model().root else {
        panic!("the root, from the channel")
    };
    assert!(row.thread.is_none(), "the panel is the thread");
    assert!(row.a11y_label.contains("The plan, edited"));
    assert!(!row.a11y_label.contains("replies"));
    assert_eq!(root.model().replies.as_deref(), Some("13 replies"));
}

#[test]
fn with_no_summary_the_loaded_replies_are_the_count() {
    let mut w = World::new();
    w.handle(Intent::OpenChannel {
        channel: id("plan"),
    });
    let page = w
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })));
    let reply = |name: &str, seq: u64, kind: MessageKind| {
        ChatMessage::new(id("plan"), id(name), seq, mei(), kind, NOW_MS - MINUTE)
    };
    let history = History {
        last_seq: 3,
        messages: vec![
            reply("r1", 1, MessageKind::Text("One".into())),
            reply("r2", 2, MessageKind::Deleted),
            reply("r3", 3, MessageKind::Text("Three".into())),
        ],
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: Vec::new(),
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
    let panel = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(
        panel.place_line, "#general · 2 replies",
        "the deleted one aside"
    );
    let root = RootModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(root.replies.as_deref(), Some("2 replies"));
}
