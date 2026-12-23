//! The forum models' tests: plain Rust, no window. An engine signed in as
//! Ada (you) runs on a scripted backend that records what it sends and says
//! only what a test queues; the wall clock is fixed ([`NOW_MS`]). `grid`:
//! the forum's grid; `post`: a new post, and a post opened; `manage`:
//! changing a post and the forum's tags.

mod grid;
mod manage;
mod post;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kizuna_client_core::backend::conversation::limits as post_rules;
use kizuna_client_core::backend::{
    ApiError, Backend, BackendError, Channel, ChannelKind, Command, CommandId, ConversationCommand,
    ConversationReply, ErrorCode, Event, FollowedThread, FollowedThreads, ForumCursor, ForumPage,
    ForumPost, ForumTag, LastMessage, MessagingCommand, MessagingReply, Moment, NewPost, PersonId,
    Profile, Push, Reply, SendOptions, Status, Thread,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::retry::HOLD_MAX;
use kizuna_client_engine::{
    ConversationIntent, Engine, Intent, MessagingIntent, Mode, Outcome, Topic,
};

use super::{
    CardTag, ForumArgs, ForumModel, ForumQuery, ForumSort, ForumState, LocalId, NewPostArgs,
    NewPostModel, POST_TAGS_MAX, POSTS_MAX, PostRights, PostState, words,
};
use crate::channel::{Calendar, Minute};
use crate::composer::{self, ComposerArgs, ComposerModel};
use crate::tests::{channel, id, list, ws};
use crate::threads::{PanelArgs, PanelModel};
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
    /// The last forum fetch sent since asked: its id and query.
    fn fetch(&self) -> (CommandId, ForumQuery) {
        let sent = std::mem::take(&mut self.0.borrow_mut().sent);
        sent.into_iter()
            .rev()
            .find_map(|(id, c)| match c {
                Command::Conversation(ConversationCommand::FetchForumPosts(q)) => Some((id, q)),
                _ => None,
            })
            .expect("a forum fetch was sent")
    }

    /// The last message send (or Retry) since asked: its command's id.
    fn last_send(&self) -> CommandId {
        let sent = std::mem::take(&mut self.0.borrow_mut().sent);
        sent.into_iter()
            .rev()
            .find_map(|(id, c)| {
                matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })).then_some(id)
            })
            .expect("a message went")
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

fn noah() -> PersonId {
    id("noah")
}

fn ideas() -> kizuna_client_core::backend::ChannelId {
    id("ideas")
}

/// #ideas, a forum in [`ws`].
fn forum_channel() -> Channel {
    Channel {
        kind: ChannelKind::Forum,
        ..channel("ideas", None, 1)
    }
}

/// The forum's tag `name` at `position`, with `emoji`.
fn tag(name: &str, emoji: &str, position: i32) -> ForumTag {
    ForumTag {
        id: id(&format!("tag-{name}")),
        channel: ideas(),
        name: name.into(),
        emoji: emoji.into(),
        position,
    }
}

/// The forum's tags, in its order.
fn tags() -> Vec<ForumTag> {
    vec![
        tag("Design", "🎨", 0),
        tag("Performance", "", 1),
        tag("Bug", "🐛", 2),
        tag("Docs", "", 3),
        tag("Mobile", "", 4),
        tag("Web", "", 5),
    ]
}

/// Post `name` titled `title` by Noah, last active `ago_min` minutes ago.
fn post(name: &str, title: &str, ago_min: i64) -> ForumPost {
    let at = NOW_MS - ago_min * MINUTE;
    ForumPost {
        thread: Thread {
            id: id(name),
            channel: ideas(),
            root: None,
            workspace: Some(ws()),
            created_by: Some(noah()),
            created_at_ms: at,
            following: false,
        },
        title: title.into(),
        tags: Vec::new(),
        pinned_at_ms: None,
        reply_count: 0,
        last_activity_ms: at,
        votes: 0,
        recent_authors: vec![noah()],
        last_message_seq: 1,
        first: Some(LastMessage {
            id: id(&format!("first-{name}")),
            author: noah(),
            text: format!("About {title}"),
            created_at_ms: at,
            unreadable: false,
        }),
    }
}

/// The sample's first page: a pinned post, then two more.
fn page() -> ForumPage {
    let mut pinned = post("search", "Search as you type", 3);
    pinned.pinned_at_ms = Some(1);
    // The post's order isn't the forum's: the card shows the forum's.
    pinned.tags = vec![id("tag-Performance"), id("tag-Design")];
    pinned.reply_count = 23;
    pinned.votes = 41;
    let mut gone = post("gone", "Gone", 60);
    gone.first = None;
    let mut locked = post("locked", "Locked", 120);
    locked.first.as_mut().unwrap().unreadable = true;
    let next = Some(ForumCursor {
        pinned: false,
        key: locked.last_activity_ms,
        post: locked.thread.id,
    });
    ForumPage {
        posts: vec![pinned, gone, locked],
        tags: tags(),
        next,
    }
}

/// An engine signed in as Ada, Noah known, #general and #ideas (a forum)
/// named in `team`.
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
        world.say(Push::ProfileUpdated(Profile::new(
            noah(),
            "noah",
            "Noah Williams",
        )));
        world.handle(Intent::FetchChannels { workspace: ws() });
        let fetch = world.script.0.borrow().last_id;
        let channels = list(vec![], vec![channel("general", None, 0), forum_channel()]);
        world.reply(
            fetch,
            Ok(Reply::Conversation(ConversationReply::Channels(channels))),
        );
        world
    }

    fn poll(&mut self) {
        self.tick += 1;
        self.engine.poll(Moment::from_millis(self.tick));
    }

    fn handle(&mut self, intent: Intent) {
        self.engine.handle(intent, Moment::from_millis(self.tick));
        self.poll();
    }

    fn say(&mut self, push: Push) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Pushed(push));
        self.poll();
    }

    fn reply(&mut self, id: CommandId, reply: Result<Reply, BackendError>) {
        self.script
            .0
            .borrow_mut()
            .events
            .push_back(Event::Reply(id, reply));
        self.poll();
    }

    /// Asks for `query`'s first page; the fetch's id.
    fn ask(&mut self, query: ForumQuery) -> CommandId {
        self.handle(Intent::Conversation(ConversationIntent::FetchForumPosts {
            query,
        }));
        self.script.fetch().0
    }

    /// You post in the forum (its first message, "Works offline."): the
    /// local id and the command carrying it.
    fn post(&mut self, post: NewPost) -> (LocalId, CommandId) {
        self.post_with(post, SendOptions::default())
    }

    /// [`Self::post`], its first message with `options` too.
    fn post_with(&mut self, post: NewPost, options: SendOptions) -> (LocalId, CommandId) {
        let options = SendOptions {
            new_post: Some(post),
            ..options
        };
        let send = MessagingIntent::Send {
            workspace: Some(ws()),
            channel: ideas(),
            text: "Works offline.".into(),
            options,
            written_at_ms: NOW_MS,
        };
        let outcome = self
            .engine
            .handle(Intent::Messaging(send), Moment::from_millis(self.tick));
        self.poll();
        let Outcome::Posted(local) = outcome else {
            panic!("not posted: {outcome:?}")
        };
        (local, self.script.last_send())
    }

    /// The server made the post sent as `id` (its first message, in its
    /// own thread's channel).
    fn posted(&mut self, id: CommandId) {
        let reply = MessagingReply::MessageSent {
            id: crate::tests::id("first-new"),
            seq: 1,
            created_at_ms: NOW_MS,
            channel: crate::tests::id("new-post"),
            next_post_at_ms: None,
        };
        self.reply(id, Ok(Reply::Messaging(reply)));
    }

    /// Asks for the forum's first page and answers with `page`.
    fn load(&mut self, query: ForumQuery, page: ForumPage) {
        let fetch = self.ask(query);
        self.reply(
            fetch,
            Ok(Reply::Conversation(ConversationReply::ForumPosts(page))),
        );
    }
}

fn args() -> ForumArgs {
    ForumArgs {
        forum: ideas(),
        workspace: Some(ws()),
        window: Window::top(Window::MAX_ROWS),
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    }
}

fn new_post_args(chosen: &[&str]) -> NewPostArgs {
    NewPostArgs {
        forum: ideas(),
        workspace: Some(ws()),
        chosen: chosen.iter().map(|n| id(&format!("tag-{n}"))).collect(),
        sent: None,
    }
}
