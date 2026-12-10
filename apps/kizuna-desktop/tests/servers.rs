//! The server picker against a fake server on a loopback port, headless: it checks the server
//! (the row says "Reachable") and goes on to signing in; a server that doesn't answer says try
//! again; an address that can't be a server's says so beside the field (C17's `Invalid`).

#![allow(clippy::unwrap_used)] // helpers outside #[test] functions too

mod support;

use std::net::TcpListener;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div,
};
use kizuna_client_engine::retry::Shown;
use kizuna_desktop::onboarding::{
    NOT_AN_ADDRESS, NOT_AN_ADDRESS_DEV, Onboarding, Step, server_address,
};
use kizuna_ui_kit::focus::{on_open, window_keys};
use support::oidc::{Exchange, Fake};
use support::{find, snapshot};

/// Onboarding at the picker, inside the kit's window keys (Tab moves focus), as the app
/// window holds it.
struct Host {
    onboarding: Entity<Onboarding>,
    root: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        window_keys(div().id("host").track_focus(&self.root).size_full())
            .child(self.onboarding.clone())
    }
}

fn picker_window<'a>(
    base: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Onboarding>, &'a mut VisualTestContext) {
    support::kit(cx);
    let base = base.to_owned();
    let (host, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        on_open(&root, window, cx);
        let onboarding = cx.new(|cx| Onboarding::new(base, None, Step::Servers, None, window, cx));
        Host { onboarding, root }
    });
    cx.run_until_parked();
    let onboarding = host.read_with(cx, |h, _| h.onboarding.clone());
    (onboarding, cx)
}

/// An address where nothing listens.
fn nowhere() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{address}")
}

#[gpui::test]
fn the_picker_goes_on_to_sign_in_once_the_server_answers(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::SignedIn);
    let (view, cx) = picker_window(&fake.base, cx);
    let picker = view.read_with(cx, |o, _| o.servers_view().unwrap());
    let first = view.read_with(cx, |o, cx| o.focus_handle(cx));
    assert!(
        cx.update(|window, _| first.is_focused(window)),
        "the list has the keys"
    );
    // The check came back before Continue: the row says so.
    let tree = snapshot(cx);
    let reachable = find(&tree, "ListBoxOption", |l| l.contains(" · Reachable · "));
    assert!(reachable.is_some(), "{}", tree.root.outline());

    picker.update_in(cx, |p, window, cx| p.continue_with_server(window, cx));
    cx.run_until_parked();
    assert!(picker.read_with(cx, |p, _| p.failure().is_none()));
    let sign_in = view.read_with(cx, |o, _| {
        assert_eq!(o.step(), Step::SignIn);
        o.sign_in_view().unwrap()
    });
    let start = sign_in.read_with(cx, |s, _| s.first_focus());
    assert!(
        cx.update(|window, _| start.is_focused(window)),
        "Sign in has the keys"
    );
}

#[gpui::test]
fn a_server_that_doesnt_answer_says_try_again(cx: &mut TestAppContext) {
    let base = nowhere();
    let (view, cx) = picker_window(&base, cx);
    let picker = view.read_with(cx, |o, _| o.servers_view().unwrap());
    let tree = snapshot(cx);
    assert!(find(&tree, "ListBoxOption", |l| l.contains("Not reachable")).is_some());

    picker.update_in(cx, |p, window, cx| p.continue_with_server(window, cx));
    cx.run_until_parked();
    let failure = picker.read_with(cx, |p, _| p.failure().cloned()).unwrap();
    assert_eq!(failure.shown, Shown::TryAgain);
    assert_eq!(
        failure.words.to_string(),
        format!("Can't reach {base}. Check your connection, then try again.")
    );
    assert_eq!(view.read_with(cx, |o, _| o.step()), Step::Servers);
}

#[gpui::test]
fn an_address_that_cant_be_a_servers_says_so_beside_the_field(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::SignedIn);
    let (view, cx) = picker_window(&fake.base, cx);
    // Tab to "Add a server" and type an address that isn't https.
    for _ in 0..4 {
        let tree = snapshot(cx);
        let at_field = find(&tree, "TextInput", |l| l == "Add a server").is_some_and(|n| n.focused);
        if at_field {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_input("http://chat.example.org");
    cx.simulate_keystrokes("enter");
    // The fake server is on this computer (a development build): the words say http:// to
    // this computer works too.
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Alert", |l| l == NOT_AN_ADDRESS_DEV).is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(
        NOT_AN_ADDRESS_DEV.contains("https://") && NOT_AN_ADDRESS_DEV.contains("http://"),
        "the words say the rule"
    );
    assert!(
        !NOT_AN_ADDRESS.contains("http://"),
        "a released build takes https only"
    );
    let picker = view.read_with(cx, |o, _| o.servers_view().unwrap());
    assert!(
        picker.read_with(cx, |p, _| p.failure().is_none()),
        "beside the field, no Retry"
    );

    // Typing again clears it; a good address joins the list, in lower case (a port nothing
    // listens on: its check fails at once, without leaving this computer).
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("HTTPS://LocalHost:1/");
    cx.simulate_keystrokes("enter");
    let tree = snapshot(cx);
    assert!(find(&tree, "Alert", |l| l == NOT_AN_ADDRESS_DEV).is_none());
    assert!(
        find(&tree, "ListBoxOption", |l| l
            .contains("https://localhost:1 · "))
        .is_some(),
        "{}",
        tree.root.outline()
    );
}

/// A development build's server (on this computer) and a released one's.
const DEV: &str = "http://127.0.0.1:7400";
const RELEASED: &str = "https://kizuna-dev.bitbound.app";

#[test]
fn a_servers_address_is_https_or_this_computer_in_a_development_build() {
    let ok = [
        ("https://chat.example.org", "https://chat.example.org"),
        ("HTTPS://Chat.Example.ORG/", "https://chat.example.org"),
        (
            "https://chat.example.org:8443/kizuna/",
            "https://chat.example.org:8443/kizuna",
        ),
        ("https://[2001:db8::1]:8443", "https://[2001:db8::1]:8443"),
        ("https://localhost:3000", "https://localhost:3000"),
    ];
    for (typed, kept) in ok {
        for server in [DEV, RELEASED] {
            assert_eq!(
                server_address(typed, server).as_deref(),
                Some(kept),
                "{typed} for {server}"
            );
        }
    }
    let this_computer = [
        ("http://localhost:3000", "http://localhost:3000"),
        ("http://127.0.0.1:8080", "http://127.0.0.1:8080"),
        ("http://[::1]:8080", "http://[::1]:8080"),
    ];
    for (typed, kept) in this_computer {
        assert_eq!(server_address(typed, DEV).as_deref(), Some(kept), "{typed}");
        assert_eq!(
            server_address(typed, RELEASED),
            None,
            "{typed}: http only in a development build"
        );
    }
    for bad in [
        "",
        "chat.example.org",
        "http://chat.example.org",
        "ftp://chat.example.org",
        "https://intranet",
        "https://ada@chat.example.org",
        "https://chat.example.org/?x=1",
        "https://chat.example.org/#top",
        "https://::1",
    ] {
        assert_eq!(server_address(bad, DEV), None, "{bad:?}");
    }
}
