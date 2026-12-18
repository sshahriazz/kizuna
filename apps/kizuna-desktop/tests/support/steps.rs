//! Keyboard steps and answers the channel tests share (S14): Tab or ↓ to a node, the server
//! answering the last command of a kind, a node's outline for a baseline.

use gpui::{Entity, VisualTestContext};
use kizuna_session::{Command, Event, PersonId, Reply, Session};

use super::{TestServer, find, poke, snapshot};

/// Ada, the test person ([`kizuna_session::init_as_server`]).
pub fn me() -> PersonId {
    PersonId::parse("00000000-0000-7000-8000-000000000001").unwrap()
}

/// Tab until the node with `role` whose name `matches` has focus.
pub fn tab_to(role: &str, matches: impl Fn(&str) -> bool, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        let tree = snapshot(cx);
        if find(&tree, role, &matches).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!("{role} never took focus:\n{}", snapshot(cx).root.outline());
}

/// ↓ until the menu item `name` is current.
pub fn down_to(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..12 {
        let tree = snapshot(cx);
        if find(&tree, "MenuItem", |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    panic!("{name} never current:\n{}", snapshot(cx).root.outline());
}

/// The outline of the node with `role` named `name`, for a baseline.
pub fn outline_of(role: &str, name: &str, cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    find(&tree, role, |l| l == name)
        .unwrap_or_else(|| panic!("no {role} {name:?}:\n{}", tree.root.outline()))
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
    let asked = server.sent(which).expect("the command went");
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

/// What the tree says, for a failed assertion.
pub fn outline(cx: &mut VisualTestContext) -> String {
    snapshot(cx).root.outline()
}
