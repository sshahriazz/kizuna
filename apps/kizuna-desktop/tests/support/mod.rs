//! What the app's tests share: the kit set up for headless windows (GPUI's test platform: no
//! window ever opens), a server that says only what a test tells it to, and a fake identity
//! server ([`oidc`]).

#![allow(dead_code)] // each test binary uses its own part of this
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

pub mod admin;
pub mod api;
pub mod arrival;
pub mod baseline;
pub mod files;
pub mod motion;
pub mod oidc;
pub mod pictures;
pub mod steps;
pub mod world;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::task::{Poll, Waker};
use std::time::Duration;

use gpui::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use kizuna_client_view::channel::Calendar;
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_session::{
    Answered, Backend, Command, CommandId, Event, Moment, Prefs, Session, Status,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::theme::{self, Preferences};

/// The tests' wall clock: 2026-12-08 12:00 UTC (a Tuesday).
pub const NOW_MS: i64 = 1_796_731_200_000;

/// The kit as the app sets it up, with motion zeroed (a fade would keep asking for frames),
/// and message and profile times read from a clock stopped at [`NOW_MS`] in UTC.
pub fn kit(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        theme::set_motion_zeroed(true, cx);
        let clock = kizuna_feature_messaging::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_messaging::set_clock(clock, cx);
        kizuna_feature_messaging::init(cx);
        let clock = kizuna_feature_inbox::Clock::fixed(NOW_MS, Calendar::default(), "UTC");
        kizuna_feature_inbox::set_clock(clock, cx);
        kizuna_feature_inbox::init(cx);
        kizuna_feature_people::init(cx);
        // Profiles' time zones: UTC and Asia/Tokyo (UTC+9) only, so no test reads the
        // machine's time zone database.
        let zones: kizuna_feature_people::ZoneOffset =
            std::sync::Arc::new(|name: &str, _| match name {
                "UTC" => Some(0),
                "Asia/Tokyo" => Some(9 * 3600),
                _ => None,
            });
        let people = kizuna_feature_people::Clock::fixed(NOW_MS, Calendar::default(), zones);
        kizuna_feature_people::set_clock(people, cx);
        let threads = kizuna_feature_threads::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_threads::set_clock(threads, cx);
        let admin = kizuna_feature_admin::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_admin::set_clock(admin, cx);
        kizuna_feature_threads::init(cx);
        let channels = kizuna_feature_channels::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_channels::set_clock(channels, cx);
        let search = kizuna_feature_search::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_search::set_clock(search, cx);
        let settings = kizuna_feature_settings::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_settings::set_clock(settings, cx);
        kizuna_feature_settings::init(cx);
        kizuna_feature_admin::init(cx);
        let forum = kizuna_feature_forum::Clock::fixed(NOW_MS, Calendar::default());
        kizuna_feature_forum::set_clock(forum, cx);
        kizuna_feature_onboarding::set_clock(kizuna_feature_onboarding::Clock::fixed(NOW_MS), cx);
    });
}

/// What the test server has to say, and what it was sent.
#[derive(Default)]
struct Wire {
    status: Option<Status>,
    events: Vec<Event>,
    sent: Vec<(CommandId, Command)>,
    /// The ids of the commands sent again.
    resent: Vec<CommandId>,
    /// Waiting for answers ([`Backend::answered`]): woken as the server says something.
    waiting: Vec<Waker>,
}

/// A server a test speaks for: connecting until the test says otherwise, answering nothing
/// by itself. What it says reaches the session at its next poll ([`poke`]).
#[derive(Clone, Default)]
pub struct TestServer(Rc<RefCell<Wire>>);

impl TestServer {
    /// The server says `event` (an [`Event::Status`] changes its connection too).
    pub fn say(&self, event: Event) {
        let mut wire = self.0.borrow_mut();
        if let Event::Status(status) = &event {
            wire.status = Some(*status);
        }
        wire.events.push(event);
        for waker in wire.waiting.drain(..) {
            waker.wake();
        }
    }

    /// The last command sent that `which` picks, and its id.
    pub fn sent(&self, which: impl Fn(&Command) -> bool) -> Option<CommandId> {
        let wire = self.0.borrow();
        wire.sent
            .iter()
            .rev()
            .find(|(_, c)| which(c))
            .map(|(id, _)| *id)
    }

    /// Every command sent that `which` picks, in order, and their ids.
    pub fn all_sent(&self, which: impl Fn(&Command) -> bool) -> Vec<CommandId> {
        let wire = self.0.borrow();
        wire.sent
            .iter()
            .filter(|(_, c)| which(c))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Whether command `id` was sent again (refused for going too fast, say).
    pub fn sent_again(&self, id: CommandId) -> bool {
        self.0.borrow().resent.contains(&id)
    }

    /// Command `id` as it was sent.
    pub fn command(&self, id: CommandId) -> Option<Command> {
        let wire = self.0.borrow();
        wire.sent
            .iter()
            .find(|(sent, _)| *sent == id)
            .map(|(_, c)| c.clone())
    }
}

impl Backend for TestServer {
    fn send(&mut self, command: Command, _: Moment) -> CommandId {
        let mut wire = self.0.borrow_mut();
        let id = CommandId::try_from(wire.sent.len()).unwrap_or(CommandId::MAX) + 1;
        wire.sent.push((id, command));
        id
    }

    fn resend(&mut self, id: CommandId, _: Command, _: Moment) {
        self.0.borrow_mut().resent.push(id);
    }

    fn poll(&mut self, _: Moment) -> Vec<Event> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }

    fn next_wake(&self) -> Option<Moment> {
        None
    }

    fn status(&self) -> Status {
        self.0.borrow().status.unwrap_or(Status::Connecting)
    }

    fn answered(&self, ids: &[CommandId]) -> Option<Answered> {
        let wire = self.0.clone();
        let ids = ids.to_vec();
        Some(Box::pin(std::future::poll_fn(move |cx| {
            let mut wire = wire.borrow_mut();
            let said = |id: &CommandId| {
                wire.events
                    .iter()
                    .any(|e| matches!(e, Event::Reply(answered, _) if answered == id))
            };
            if ids.iter().all(said) {
                return Poll::Ready(());
            }
            wire.waiting.push(cx.waker().clone());
            Poll::Pending
        })))
    }
}

/// A live session signed in as "Ada" on a [`TestServer`].
pub fn signed_in(cx: &mut TestAppContext) -> (Entity<Session>, TestServer) {
    let server = TestServer::default();
    let backend = Box::new(server.clone());
    let session = cx.update(|cx| kizuna_session::init_as_server(backend, cx));
    (session, server)
}

/// [`signed_in`], with HTTP calls (file downloads) going to `base`.
pub fn signed_in_at(cx: &mut TestAppContext, base: &str) -> (Entity<Session>, TestServer) {
    let server = TestServer::default();
    let backend = Box::new(server.clone());
    let session = cx.update(|cx| kizuna_session::init_as_server_at(backend, base, cx));
    (session, server)
}

/// The session hears what the test server said (Try again polls it at once).
pub fn poke(session: &Entity<Session>, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();
}

/// Moves the clock on by `by`, running what falls due.
pub fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

/// The app's window on `session`, opened headless.
pub fn window<'a>(
    session: &Entity<Session>,
    cx: &'a mut TestAppContext,
) -> (Entity<AppView>, &'a mut VisualTestContext) {
    let session = session.clone();
    let (view, cx) = cx.add_window_view(|window, cx| AppView::new(session, None, window, cx));
    cx.run_until_parked();
    (view, cx)
}

/// A state folder of the test's own, gone when the test ends (even a failing one).
pub struct Scratch(pub Prefs);

impl Scratch {
    /// `name`'s folder, empty.
    pub fn new(name: &str) -> Self {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("kizuna-desktop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(Prefs::at(dir))
    }

    /// Something of the signed-in person's kept on this device (`Prefs::account`).
    pub fn keep_for_the_person(&self) {
        self.0.account().save("rail", &vec!["w1"]).unwrap();
    }

    /// Whether it is still kept.
    pub fn kept_for_the_person(&self) -> bool {
        self.0.account().load::<Vec<String>>("rail").is_some()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.dir());
    }
}

/// The window's accessibility tree as screen readers get it now.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The tree from the last frame drawn, without forcing a full redraw first: what a screen
/// reader has after a partial redraw (`snapshot` refreshes, which redraws every view).
pub fn tree_now(cx: &mut VisualTestContext) -> Snapshot {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The node with `role` whose name `matches`, if the tree has one.
pub fn find<'a>(
    tree: &'a Snapshot,
    role: &str,
    matches: impl Fn(&str) -> bool,
) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref().is_some_and(&matches))
}

/// Enter or Space on the focused control: the kit's buttons press on key-up, so both halves.
pub fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// What the window shows, by name.
pub fn stage(view: &Entity<AppView>, cx: &mut VisualTestContext) -> &'static str {
    view.read_with(cx, |v, _| match v.stage() {
        Stage::Launch(_) => "launch",
        Stage::Onboarding(_) => "onboarding",
        Stage::Main(_) => "main",
        Stage::Update(_) => "update",
    })
}

/// The thin views between the window and the message list (the banner, the main pane, the
/// channel screen and the list's pass). Uncached, they draw again whenever the window draws, so
/// a message row's motion redraws that row alone (docs/04 §7.3 "Row", the gap audit's G51).
pub const THIN: [&str; 4] = [
    kizuna_desktop::shell::names::BANNER_VIEW,
    kizuna_desktop::shell::names::MAIN_VIEW,
    kizuna_feature_messaging::names::SCREEN_VIEW,
    kizuna_feature_messaging::names::LIST_VIEW,
];

/// The cached views that drew, by name: `drawn` less the [`THIN`] ones, which draw with any.
pub fn regions(drawn: std::collections::BTreeMap<&'static str, u64>) -> Vec<&'static str> {
    drawn.into_keys().filter(|v| !THIN.contains(v)).collect()
}
