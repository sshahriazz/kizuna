//! What the settings tests share (S17): opening Settings on a page, finding and pressing its
//! controls by name, and answering what it asked the server.

#![allow(dead_code)] // each test binary uses its own part of this
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::audit::SecurityKind;
use kizuna_client_core::backend::{AuditEntry, ComplianceCommand};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Shell;
use kizuna_feature_settings::{Page, SettingsScreen};
use kizuna_session::{
    Command, DeviceSession, Event, IdentityCommand, PersonId, Platform, Reply, Session,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::focus;

use crate::support::world::{id, shell};
use crate::support::{NOW_MS, TestServer, activate, find, poke, snapshot};

pub mod picture;
pub mod profile;

pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 24 * HOUR;

/// Ada, the test person ([`kizuna_session::init_as_server`]).
pub fn me() -> PersonId {
    PersonId::parse("00000000-0000-7000-8000-000000000001").unwrap()
}

/// A session `name` used `seen_ago` ms ago, on `platform`; this device if `current`.
pub fn session(name: &str, platform: Platform, seen_ago: i64, current: bool) -> DeviceSession {
    DeviceSession {
        id: id(name),
        device_name: name.into(),
        platform,
        app_version: "0.4.2".into(),
        place: "Lagos, Nigeria".into(),
        last_seen_at_ms: NOW_MS - seen_ago,
        is_current: current,
    }
}

/// An entry of security activity, `ago` ms ago, on the MacBook Pro in Lagos.
pub fn entry(name: &str, ago: i64, action: &str, kind: SecurityKind, count: u32) -> AuditEntry {
    let mut e = AuditEntry::new(id(name), NOW_MS - ago, action);
    e.kind = Some(kind);
    e.count = count;
    e.device = "MacBook Pro".into();
    e.place = "Lagos, Nigeria".into();
    e
}

pub fn fetch_sessions(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::FetchSessions))
}

pub fn fetch_requests(c: &Command) -> bool {
    matches!(c, Command::Compliance(ComplianceCommand::FetchDataRequests))
}

/// The name of what has focus.
pub fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// Whether any node's name `matches`.
pub fn labelled(tree: &Snapshot, matches: impl Fn(&str) -> bool) -> bool {
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref().is_some_and(&matches))
}

/// ⌘, opens Settings, with the preferences' sync installed as the app installs it (no file
/// kept on this device); its screen.
pub fn open(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<SettingsScreen> {
    cx.update(|_, cx| kizuna_feature_settings::appearance::install(None, cx));
    cx.simulate_keystrokes("secondary-,");
    cx.run_until_parked();
    screen(&shell(view, cx), cx).expect("⌘, opened Settings")
}

/// Settings, while open.
pub fn screen(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Entity<SettingsScreen>> {
    cx.update(|_, cx| shell.read(cx).settings_screen().cloned())
}

/// Settings open at `page`.
pub fn open_at(
    view: &Entity<AppView>,
    page: Page,
    cx: &mut VisualTestContext,
) -> Entity<SettingsScreen> {
    let screen = open(view, cx);
    cx.update(|window, cx| screen.update(cx, |s, cx| s.show(page, window, cx)));
    cx.run_until_parked();
    screen
}

/// Tab until the node with `role` named `name` has focus.
pub fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    for _ in 0..80 {
        let tree = snapshot(cx);
        if find(&tree, role, |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!(
        "{role} {name:?} never took focus:\n{}",
        snapshot(cx).root.outline()
    );
}

/// Tab to the button named `name` and press it.
pub fn press(name: &str, cx: &mut VisualTestContext) {
    tab_to("Button", name, cx);
    activate(cx, "enter");
}

/// The page's landmark, for a baseline.
pub fn page_outline(title: &str, cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    find(&tree, "Main", |l| l == title)
        .unwrap_or_else(|| panic!("no page {title:?}:\n{}", tree.root.outline()))
        .outline()
}

/// The server answers the last command `which` picks with `reply`.
pub fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    which: impl Fn(&Command) -> bool,
    reply: Reply,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(which).expect("the page asked the server");
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}
