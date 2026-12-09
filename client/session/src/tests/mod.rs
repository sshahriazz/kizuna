//! The binding's tests (GPUI, no window): the engine driven through
//! [`Session`], as views use it. C15 moves the logic's into the engine as
//! plain Rust; these keep the wiring covered until then.

use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::Command;

use super::*;

mod connection;
mod directory;
mod guards;
mod history;
mod sending;

fn start(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(init_mock)
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

/// What screens show, as the session says.
fn shown(session: &Entity<Session>, cx: &mut TestAppContext) -> ScreenState {
    session.read_with(cx, |s, _| s.screen_state())
}

fn said(session: &Entity<Session>, cx: &mut TestAppContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

/// The server's code and words in `e`, once checked for the error id the
/// server sends with every error.
fn coded(e: &BackendError) -> Option<(ErrorCode, String)> {
    let BackendError::Api(e) = e else {
        return None;
    };
    assert!(e.error_id.is_some(), "an error id: {e:?}");
    Some((e.code.known()?, e.message.clone()))
}

/// The signed-in test person's id ("Ada").
const ME: &str = "00000000-0000-7000-8000-0000000000ae";

fn me() -> PersonId {
    PersonId::parse(ME).unwrap()
}

/// An id for `name` (here, the mock's way: stable per name).
fn person(name: &str) -> PersonId {
    kizuna_client_core::mock::person_id(name)
}

/// An invite the simulation knows (its workspace is "Garden").
const GARDEN: &str = "https://chat.example.org/invite/8XK2-PQ7M-4D9R";

/// Everything the session told views, from now on.
fn listen(
    session: &Entity<Session>,
    cx: &mut TestAppContext,
) -> (
    std::rc::Rc<std::cell::RefCell<Vec<SessionEvent>>>,
    gpui::Subscription,
) {
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = heard.clone();
    let sub = cx.update(|cx| {
        cx.subscribe(session, move |_, e: &SessionEvent, _| {
            seen.borrow_mut().push(e.clone());
        })
    });
    (heard, sub)
}

fn connected_mock(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(|cx| init(Box::new(MockBackend::connected()), cx))
}

/// The workspace made through the session.
fn made(
    session: &Entity<Session>,
    name: &str,
    kind: WorkspaceKind,
    cx: &mut TestAppContext,
) -> WorkspaceId {
    let (heard, _sub) = listen(session, cx);
    let id = session
        .update(cx, |s, cx| s.create_workspace(name, kind, cx))
        .expect("sent");
    wait(cx, 20);
    let made = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))))
            if *got == id =>
        {
            Some(w.id)
        }
        _ => None,
    });
    made.expect("made")
}

fn channel_names(
    session: &Entity<Session>,
    workspace: WorkspaceId,
    cx: &mut TestAppContext,
) -> Vec<String> {
    session.read_with(cx, |s, _| {
        s.channels()
            .get(workspace)
            .map(|l| l.channels.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default()
    })
}

type Shared<T> = std::rc::Rc<std::cell::RefCell<Vec<T>>>;

/// The mock, with events a test slips in (a `Welcome`, a sign-out) and the
/// commands it was sent; the answers (and pushes) of the commands in
/// `lost` are lost on the way back, as if the connection dropped after the
/// server committed them.
struct Injecting {
    mock: MockBackend,
    inject: Shared<Event>,
    sent: Shared<Command>,
    /// The ids of the commands in `sent`, in order (a resend's too).
    ids: Shared<CommandId>,
    lost: Shared<CommandId>,
    /// Commands sent again (Retry), by id.
    resent: Shared<CommandId>,
}

impl Injecting {
    fn new(mock: MockBackend) -> Self {
        Self {
            mock,
            inject: Shared::default(),
            sent: Shared::default(),
            ids: Shared::default(),
            lost: Shared::default(),
            resent: Shared::default(),
        }
    }
}

impl Backend for Injecting {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.sent.borrow_mut().push(command.clone());
        let id = self.mock.send(command, now);
        self.ids.borrow_mut().push(id);
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.resent.borrow_mut().push(id);
        self.sent.borrow_mut().push(command.clone());
        self.ids.borrow_mut().push(id);
        self.mock.resend(id, command, now);
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut *self.inject.borrow_mut());
        let mut gone = Vec::new();
        let mut lost = self.lost.borrow_mut();
        for event in self.mock.poll(now) {
            match event {
                Event::Reply(
                    id,
                    Ok(Reply::Messaging(MessagingReply::MessageSent { id: message, .. })),
                ) if lost.contains(&id) => {
                    lost.retain(|l| *l != id);
                    gone.push(message);
                    events.push(Event::Reply(
                        id,
                        Err(BackendError::Api(ApiError::new(
                            ErrorCode::Unavailable,
                            "The connection dropped before the answer came.",
                        ))),
                    ));
                }
                Event::Pushed(Push::MessagePosted(m)) if gone.contains(&m.id) => {}
                other => events.push(other),
            }
        }
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        self.mock.simulate(simulation, now)
    }
}

/// A session standing in for one signed in to a server (the mock as the
/// server, with events a test slips in), and the commands it sent.
fn signed_in(cx: &mut TestAppContext) -> (Entity<Session>, Shared<Event>, Shared<Command>) {
    signed_in_with(MockBackend::connected(), cx)
}

/// As [`signed_in`], on `mock`.
fn signed_in_with(
    mock: MockBackend,
    cx: &mut TestAppContext,
) -> (Entity<Session>, Shared<Event>, Shared<Command>) {
    let backend = Injecting::new(mock);
    let (inject, sent) = (backend.inject.clone(), backend.sent.clone());
    let session = live_on(Box::new(backend), Some(ada()), Host::default(), cx);
    (session, inject, sent)
}

/// A live session on `backend`, signed in as `account` (`None`: nobody),
/// with what the host supplies (`host`).
fn live_on(
    backend: Box<dyn Backend>,
    account: Option<StoredSession>,
    host: Host,
    cx: &mut TestAppContext,
) -> Entity<Session> {
    cx.update(|cx| crate::start(backend, Mode::Live { account }, host, cx))
}

/// "Me" (Ada), signed in.
fn ada() -> StoredSession {
    StoredSession {
        token: "t".into(),
        session_id: "s".into(),
        device_id: "d".into(),
        principal: kizuna_client_core::sign_in::Principal {
            id: ME.into(),
            username: "ada".into(),
            username_confirmed: true,
            display_name: "Ada".into(),
        },
    }
}

/// A workspace made and its channels loaded: (workspace, #general, #random).
fn team_with_channels(
    session: &Entity<Session>,
    cx: &mut TestAppContext,
) -> (WorkspaceId, ChannelId, ChannelId) {
    let team = made(session, "Acme", WorkspaceKind::Team, cx);
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    wait(cx, 20);
    let (general, random) = session.read_with(cx, |s, _| {
        let list = s.channels().get(team).unwrap();
        (
            list.channel_named("general").unwrap().id,
            list.channel_named("random").unwrap().id,
        )
    });
    (team, general, random)
}

fn subscribes(sent: &Shared<Command>) -> Vec<Vec<ChannelId>> {
    sent.borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::SubscribeChannels { channels }) => {
                Some(channels.clone())
            }
            _ => None,
        })
        .collect()
}

fn texts(
    session: &Entity<Session>,
    channel: ChannelId,
    cx: &mut TestAppContext,
) -> Vec<(u64, String)> {
    session.read_with(cx, |s, _| {
        s.messages()
            .get(channel)
            .iter()
            .map(|m| (m.seq, m.text().unwrap_or("(joined)").to_owned()))
            .collect()
    })
}

fn posted(channel: ChannelId, id: u128, seq: u64, author: &str, text: &str) -> Event {
    let author = if author == "me" { me() } else { person(author) };
    Event::Pushed(Push::MessagePosted(ChatMessage {
        channel_id: channel,
        id: Id::from_u128(id),
        seq,
        author_id: author,
        kind: MessageKind::Text(text.into()),
        created_at_ms: 1,
    }))
}

fn history_asked(sent: &Shared<Command>) -> Vec<HistoryAnchor> {
    sent.borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => {
                Some(anchor.clone())
            }
            _ => None,
        })
        .collect()
}

fn loaded(
    session: &Entity<Session>,
    channel: ChannelId,
    cx: &mut TestAppContext,
) -> (u64, u64, usize) {
    session.read_with(cx, |s, _| {
        let all = s.messages().get(channel);
        (
            all.first().map_or(0, |m| m.seq),
            all.last().map_or(0, |m| m.seq),
            all.len(),
        )
    })
}
