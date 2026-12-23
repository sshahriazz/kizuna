//! The binding's tests: only the wiring. The engine's behaviour is tested
//! in plain Rust on a fake clock (`client/engine/tests/engine`, C15); these
//! check what the binding adds: topics and notices become
//! [`SessionEvent`]s (`events`), each topic notifies only its own entity
//! (`watches`), a change redraws only the views that show it, counted in a
//! headless window on fixture regions (`render_counts`, `regions`), a
//! countdown fed by a view model redraws once a shown second
//! (`countdown`), the engine is polled at its next wake and the "Slow down"
//! countdown's watch ticks (`connection`), effects run with what the
//! host supplies (`guards`), the OS's sleep, wake and network reach
//! the engine (`os`), and each person's local database opens and is wiped
//! with their session (`local`).

use std::time::Duration;

use gpui::TestAppContext;

use super::*;

mod connection;
mod countdown;
mod events;
mod faces;
mod guards;
mod local;
mod os;
mod regions;
mod render_counts;
mod watches;

fn start(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(init_mock)
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

/// Lets the mock answer what is on its way, and what that asks in turn.
fn settle(cx: &mut TestAppContext) {
    for _ in 0..5 {
        wait(cx, 20);
    }
}

/// Polls the engine now (what a test slipped in arrives), with no time
/// passing, and lets views catch up.
fn poll(session: &Entity<Session>, cx: &mut TestAppContext) {
    session.update(cx, |s, cx| s.pump(cx));
    cx.run_until_parked();
}

/// What screens show, as the session says.
fn shown(session: &Entity<Session>, cx: &mut TestAppContext) -> ScreenState {
    session.read_with(cx, |s, _| s.screen_state())
}

fn said(session: &Entity<Session>, cx: &mut TestAppContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

/// The signed-in test person's id ("Ada").
const ME: &str = "00000000-0000-7000-8000-0000000000ae";

fn me() -> PersonId {
    PersonId::parse(ME).unwrap()
}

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

type Shared<T> = std::rc::Rc<std::cell::RefCell<Vec<T>>>;

/// The mock, with events a test slips in (a `Welcome`, a sign-out).
struct Injecting {
    mock: MockBackend,
    inject: Shared<Event>,
}

impl Injecting {
    fn new(mock: MockBackend) -> Self {
        Self {
            mock,
            inject: Shared::default(),
        }
    }
}

impl Backend for Injecting {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.mock.send(command, now)
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.mock.resend(id, command, now);
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut *self.inject.borrow_mut());
        events.extend(self.mock.poll(now));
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
/// server, with events a test slips in).
fn signed_in(cx: &mut TestAppContext) -> (Entity<Session>, Shared<Event>) {
    let backend = Injecting::new(MockBackend::connected());
    let inject = backend.inject.clone();
    let session = live_on(Box::new(backend), Some(ada()), Host::default(), cx);
    (session, inject)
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

/// A team made and its channels loaded: (team, #general).
fn team_with_general(
    session: &Entity<Session>,
    cx: &mut TestAppContext,
) -> (WorkspaceId, ChannelId) {
    let team = made(session, "Acme", WorkspaceKind::Team, cx);
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    wait(cx, 20);
    let general = session.read_with(cx, |s, _| {
        s.channels()
            .get(team)
            .unwrap()
            .channel_named("general")
            .unwrap()
            .id
    });
    (team, general)
}

/// Message `id` (as a number) posted live to `channel` by `author`.
fn posted(channel: ChannelId, id: u128, seq: u64, author: &str, text: &str) -> Event {
    let author = kizuna_client_core::mock::person_id(author);
    let kind = MessageKind::Text(text.into());
    let m = ChatMessage::new(channel, Id::from_u128(id), seq, author, kind, 1);
    Event::Pushed(Push::MessagePosted(Box::new(m), None))
}
