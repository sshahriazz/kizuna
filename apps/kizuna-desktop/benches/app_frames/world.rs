//! The app the bench draws, headless: the platform's text shaping and its GPU renderer, GPUI's
//! test platform for the rest (no window opens, so it is safe to run while you work), the kit as
//! the app sets it up (the default identity, motion on).
//!
//! The server is the simulated one ([`MockBackend`], a test fixture: it answers every command
//! after its round trip), so the app comes to rest as it does against a real server: nothing
//! waits for an answer, and "Syncing…" isn't showing. Its round trip is the bench's to move
//! ([`Rtt`]), as a live connection's heartbeat moves it.
//!
//! The window is v1's size (1200 × 760, a wide window) on the shell: workspace "Acme" (a
//! team) with v1's four channels, #general open, focus in the shell.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, AppContext as _, Entity, Focusable as _, HeadlessAppContext, px, size,
};
use kizuna_client_core::backend::{IdempotencyKey, Notify};
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::shell::Shell;
use kizuna_session::{
    Backend, ChannelId, Command, CommandId, Event, Lifecycle, MockBackend, Moment, RenderCounts,
    Session, Simulation, Status, WorkspaceKind,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::theme::Preferences;

use crate::drive;

/// v1's window.
pub const WIDTH: f32 = 1200.0;
pub const HEIGHT: f32 = 760.0;
/// v1's channels, in the order its switching phase opens them.
pub const CHANNELS: [&str; 4] = ["general", "design", "dev-ops", "random"];
/// Frames drawn while the app comes to rest (the launch screen leaving, replies arriving).
const SETTLE_FRAMES: usize = 120;

/// The round trip the bench sets: the session hears it at its next poll.
#[derive(Clone, Default)]
pub struct Rtt(Rc<Cell<Option<Duration>>>);

impl Rtt {
    pub fn set(&self, ms: u64) {
        self.0.set(Some(Duration::from_millis(ms)));
    }
}

/// The simulated server, its round trip the bench's.
struct Server {
    mock: MockBackend,
    next: Rtt,
    /// The round trip reported last (the mock's until the bench sets one).
    rtt: Option<Duration>,
}

impl Backend for Server {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.mock.send(command, now)
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.mock.resend(id, command, now);
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        self.mock.key(id)
    }

    fn send_keyed(&mut self, command: Command, key: IdempotencyKey, now: Moment) -> CommandId {
        self.mock.send_keyed(command, key, now)
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = self.mock.poll(now);
        if let Some(rtt) = self.next.0.take()
            && self.mock.status().is_connected()
        {
            self.rtt = Some(rtt);
            events.push(Event::Status(Status::Connected { rtt }));
        }
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        match (self.mock.status(), self.rtt) {
            (Status::Connected { .. }, Some(rtt)) => Status::Connected { rtt },
            (status, _) => status,
        }
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        self.mock.simulate(simulation, now)
    }

    fn retry_now(&mut self, now: Moment) {
        self.mock.retry_now(now);
    }

    fn set_session(&mut self, token: Option<String>) {
        self.mock.set_session(token);
    }

    fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        self.mock.lifecycle(change, now);
    }

    fn news(&self) -> Option<Arc<Notify>> {
        self.mock.news()
    }
}

/// A headless app with the kit set up as the app sets it up.
pub fn headless() -> HeadlessAppContext {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    cx
}

/// A session signed in to the simulated server, connected, each channel starting with
/// `history` messages, and the handle moving its round trip.
pub fn session(cx: &mut HeadlessAppContext, history: u64) -> (Entity<Session>, Rtt) {
    let rtt = Rtt::default();
    let server = Server {
        mock: MockBackend::connected().with_history(history),
        next: rtt.clone(),
        rtt: None,
    };
    let session = cx.update(|cx| kizuna_session::init_as_server(Box::new(server), cx));
    (session, rtt)
}

/// The app's window on the shell, at rest.
pub struct World {
    pub cx: HeadlessAppContext,
    pub window: AnyWindowHandle,
    pub session: Entity<Session>,
    pub rtt: Rtt,
    pub shell: Entity<Shell>,
    /// [`CHANNELS`]' ids, in that order.
    pub channels: Vec<ChannelId>,
    pub counts: RenderCounts,
}

impl World {
    /// Opens the app's window, makes the workspace and its channels (each starting with
    /// `history` messages), and waits until it rests.
    pub fn open(history: u64) -> Self {
        let mut cx = headless();
        let counts = cx.update(RenderCounts::install);
        let (session, rtt) = session(&mut cx, history);
        let view = {
            let session = session.clone();
            cx.open_window(size(px(WIDTH), px(HEIGHT)), move |window, cx| {
                cx.new(|cx| AppView::new(session, None, window, cx))
            })
            .expect("headless window")
        };
        let app = cx.update(|cx| view.entity(cx)).expect("the app's view");
        let window: AnyWindowHandle = view.into();
        drive::settle(&mut cx, window, SETTLE_FRAMES);

        session.update(&mut cx, |s, cx| {
            let _ = s.create_workspace("Acme", WorkspaceKind::Team, cx);
        });
        drive::settle(&mut cx, window, SETTLE_FRAMES);
        let workspace = cx
            .update(|cx| session.read(cx).workspaces().list().first().map(|w| w.id))
            .expect("the workspace was made");
        session.update(&mut cx, |s, cx| {
            for name in ["design", "dev-ops"] {
                let _ = s.create_channel(workspace, name, None, format!("All about {name}"), cx);
            }
        });
        drive::settle(&mut cx, window, SETTLE_FRAMES);

        let channels = cx.update(|cx| {
            let s = session.read(cx);
            let list = s.channels().get(workspace).expect("the channels loaded");
            CHANNELS
                .iter()
                .map(|name| {
                    list.channels
                        .iter()
                        .find(|c| c.name == *name)
                        .map(|c| c.id)
                        .unwrap_or_else(|| panic!("#{name} is in the sidebar"))
                })
                .collect::<Vec<_>>()
        });
        let shell = cx
            .update(|cx| match app.read(cx).stage() {
                Stage::Main(shell) => Some(shell.clone()),
                _ => None,
            })
            .expect("the window is on the shell");
        // Focus in the shell, as after a click into it: its actions reach it.
        cx.update_window(window, |_, window, cx| {
            let handle = shell.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        })
        .expect("window");
        drive::settle(&mut cx, window, SETTLE_FRAMES);
        Self {
            cx,
            window,
            session,
            rtt,
            shell,
            channels,
            counts,
        }
    }

    /// The frame budget (`budget-frame`, 8 ms): no frame's work may take longer.
    pub fn budget(&mut self) -> Duration {
        self.cx.update(|cx| cx.theme().motion.budget.frame.cpu)
    }
}

impl World {
    /// Focus in the composer, as after a click into it.
    pub fn focus_composer(&mut self) {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, window, cx| {
                let handle = shell.read(cx).composer().read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            })
            .expect("window");
        self.settle(2);
    }

    /// How many characters the composer holds.
    pub fn composer_chars(&mut self) -> usize {
        let shell = self.shell.clone();
        self.cx.update(|cx| {
            let composer = shell.read(cx).composer().read(cx);
            composer
                .editor()
                .read(cx)
                .editor()
                .plain_text()
                .chars()
                .count()
        })
    }

    /// The oldest message loaded in the open channel (its seq), if any.
    pub fn oldest_loaded(&mut self) -> Option<u64> {
        let (session, shell) = (self.session.clone(), self.shell.clone());
        self.cx.update(|cx| {
            let channel = shell.read(cx).nav().read(cx).channel()?;
            let window = session.read(cx).messages().window(channel)?;
            window.messages().first().map(|m| m.seq)
        })
    }
}
