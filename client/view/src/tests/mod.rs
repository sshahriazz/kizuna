//! The crate's tests: plain Rust, no window. An engine runs on a scripted
//! backend ([`Script`]) that answers only what a test says, so a test
//! moves exactly the topics it means to. `rules` proves the crate docs'
//! rules on the example model; `window` tests the window; `body` the
//! render form's rules; each model's own tests sit beside it.

mod body;
mod inbox;
mod inbox_levels;
mod invites;
mod invites_received;
mod onboarding;
mod opening;
mod people;
mod rules;
mod shell;
mod window;
pub(crate) mod workspaces;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, Category, Channel, ChannelKind, ChannelList, Command, CommandId, ConversationReply,
    Event, Id, Moment, Reply, Status, WorkspaceChannels, WorkspaceId,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{Engine, Intent, Mode, Outcome};

/// What the scripted backend will say.
struct Seen {
    last_id: CommandId,
    events: VecDeque<Event>,
    status: Status,
    sent: Vec<(CommandId, Command)>,
}

/// A backend that only says what the test queues (shared with the test).
#[derive(Clone)]
pub(crate) struct Script(Rc<RefCell<Seen>>);

impl Script {
    /// The next poll returns `event` (after those queued before it).
    pub(crate) fn say(&self, event: Event) {
        self.0.borrow_mut().events.push_back(event);
    }

    /// What was sent since last asked.
    pub(crate) fn take_sent(&self) -> Vec<(CommandId, Command)> {
        std::mem::take(&mut self.0.borrow_mut().sent)
    }

    /// The connection is `status` from the next poll on.
    pub(crate) fn connection(&self, status: Status) {
        let mut seen = self.0.borrow_mut();
        seen.status = status;
        seen.events.push_back(Event::Status(status));
    }

    /// The id of the last command sent.
    pub(crate) fn last_id(&self) -> CommandId {
        self.0.borrow().last_id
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

    fn resend(&mut self, _id: CommandId, _command: Command, _now: Moment) {}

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

/// The fake clock's only moment (nothing here waits).
pub(crate) fn now() -> Moment {
    Moment::from_millis(1)
}

/// A test's id named `name`: its letters as the id's bytes (zeros after),
/// so ids read as names and different names differ (at most 16 bytes).
pub(crate) fn id<T>(name: &str) -> Id<T> {
    assert!(name.len() <= 16, "a test id's name is at most 16 bytes");
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    Id::from_bytes(bytes)
}

/// The workspace most tests list.
pub(crate) fn ws() -> WorkspaceId {
    id("team")
}

/// An engine on a scripted backend, connected, on the simulation (so
/// nothing is fetched by itself), polled once.
pub(crate) fn engine() -> (Engine, Script) {
    let script = Script(Rc::new(RefCell::new(Seen {
        last_id: 0,
        events: VecDeque::new(),
        status: Status::Connected {
            rtt: Duration::from_millis(10),
        },
        sent: Vec::new(),
    })));
    let mut engine = Engine::new(Box::new(script.clone()), Mode::Sample);
    engine.poll(now());
    (engine, script)
}

/// An engine signed in to a (scripted) server, polled once.
pub(crate) fn live_engine() -> (Engine, Script) {
    let script = Script(Rc::new(RefCell::new(Seen {
        last_id: 0,
        events: VecDeque::new(),
        status: Status::Connected {
            rtt: Duration::from_millis(10),
        },
        sent: Vec::new(),
    })));
    let account = StoredSession {
        token: "secret".into(),
        session_id: "session".into(),
        device_id: "device".into(),
        principal: Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            display_name: "Ada".into(),
            username_confirmed: true,
        },
    };
    let mode = Mode::Live {
        account: Some(account),
    };
    let mut engine = Engine::new(Box::new(script.clone()), mode);
    engine.poll(now());
    (engine, script)
}

/// Asks for `workspace`'s channels; the fetch's id (the answer is the
/// test's to give).
pub(crate) fn ask(engine: &mut Engine, workspace: WorkspaceId) -> CommandId {
    let Outcome::Sent(id) = engine.handle(Intent::FetchChannels { workspace }, now()) else {
        panic!("a fetch is always sent")
    };
    engine.poll(now());
    id
}

/// Fetches `list` for its workspace, answered at once.
pub(crate) fn load(engine: &mut Engine, script: &Script, list: WorkspaceChannels) {
    let id = ask(engine, list.workspace_id);
    script.say(Event::Reply(
        id,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    engine.poll(now());
}

/// Opens `channel` (it becomes the selected row).
pub(crate) fn open(engine: &mut Engine, channel: &str) {
    engine.handle(
        Intent::OpenChannel {
            channel: id(channel),
        },
        now(),
    );
    engine.poll(now());
}

/// `workspace`'s list of `categories` and `channels`, in the store's order.
pub(crate) fn list_in(
    workspace: WorkspaceId,
    categories: Vec<Category>,
    channels: Vec<Channel>,
) -> WorkspaceChannels {
    let mut list = WorkspaceChannels {
        workspace_id: workspace,
        categories,
        channels,
        channel_list: ChannelList::All,
        may_create_channels: true,
        may_create_categories: false,
    };
    list.sort();
    list
}

/// [`ws`]'s list.
pub(crate) fn list(categories: Vec<Category>, channels: Vec<Channel>) -> WorkspaceChannels {
    list_in(ws(), categories, channels)
}

/// Category `name` at `position` in [`ws`].
pub(crate) fn category(name: &str, position: i32) -> Category {
    Category {
        id: id(name),
        workspace_id: ws(),
        name: name.into(),
        position,
    }
}

/// A public text channel `name` in [`ws`], in `category` (if any), at
/// `position`.
pub(crate) fn channel(name: &str, category: Option<&str>, position: i32) -> Channel {
    Channel {
        id: id(name),
        workspace_id: ws(),
        kind: ChannelKind::Text,
        category_id: category.map(id),
        name: name.into(),
        topic: String::new(),
        position,
        member_count: 3,
        is_private: false,
        created_by: None,
        created_at_ms: 1,
        can_post: true,
        can_mention_everyone: false,
        joined: true,
        hidden: false,
        slowmode_seconds: 0,
    }
}
