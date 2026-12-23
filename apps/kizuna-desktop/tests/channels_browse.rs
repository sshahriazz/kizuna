//! The channel browser's search (G149), live and headless: one request once the typing pauses
//! (Enter: at once), an older answer never replacing a newer one, words too long said under the
//! field and never sent, the rows staying while the next answer is on its way, a failure with
//! Try again, the row the keyboard is on scrolled into view, and how to find the channels past
//! the ones listed.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::conversation::limits::{BROWSE_QUERY_MAX, BROWSE_QUERY_TOO_LONG};
use kizuna_client_view::channels::words;
use kizuna_desktop::shell::Place;
use kizuna_session::{
    ApiError, BackendError, Command, CommandId, ConversationCommand, ConversationReply, ErrorCode,
    Event, Reply, Session,
};
use support::admin::{outline, pause, press};
use support::world::{channel, id, shell, shell_window};
use support::{TestServer, find, poke, snapshot};

struct Browser<'a> {
    server: TestServer,
    session: Entity<Session>,
    cx: &'a mut VisualTestContext,
}

/// The browser open, its first list answered with `names`.
fn browser<'a>(names: &[String], cx: &'a mut TestAppContext) -> Browser<'a> {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1200.0), px(600.0)));
    shell(&view, cx).update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::BrowseChannels, cx));
    });
    cx.run_until_parked();
    let mut b = Browser {
        server,
        session,
        cx,
    };
    let (asked, query) = b.asked().pop().expect("asked as it opens");
    assert_eq!(query, "", "every channel");
    b.answer(asked, names);
    b
}

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("team-{i}")).collect()
}

impl Browser<'_> {
    fn asked(&self) -> Vec<(CommandId, String)> {
        let browse = |c: &Command| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::BrowseChannels { .. })
            )
        };
        self.server
            .all_sent(browse)
            .into_iter()
            .filter_map(|id| match self.server.command(id) {
                Some(Command::Conversation(ConversationCommand::BrowseChannels {
                    query, ..
                })) => Some((id, query)),
                _ => None,
            })
            .collect()
    }

    fn answer(&mut self, asked: CommandId, names: &[String]) {
        let channels = names
            .iter()
            .zip(1..)
            .map(|(name, position)| channel("acme", name, position))
            .collect();
        let reply = ConversationReply::Browsed {
            workspace: id("acme"),
            channels,
        };
        let reply = Reply::Conversation(reply);
        self.server.say(Event::Reply(asked, Ok(reply)));
        poke(&self.session, self.cx);
    }

    fn has(&mut self, name: &str) -> bool {
        find(&snapshot(self.cx), "ListBoxOption", |l| {
            l.starts_with(&format!("{name},"))
        })
        .is_some()
    }

    fn focus_field(&mut self) {
        support::admin::tab_to("TextInput", words::BROWSE_SEARCH, self.cx);
    }
}

#[gpui::test]
fn typing_is_one_search_a_pause_and_the_rows_stay_meanwhile(cx: &mut TestAppContext) {
    let mut b = browser(&names(3), cx);
    b.focus_field();
    b.cx.simulate_input("team-1");
    assert_eq!(b.asked().len(), 1, "the typing goes on");
    pause(b.cx);
    let first = b.asked()[1].clone();
    assert_eq!((b.asked().len(), first.1.as_str()), (2, "team-1"));
    assert!(b.has("team-2"), "what shows stays until the answer");
    // Enter searches at once; the older answer is dropped.
    b.cx.simulate_input("0");
    b.cx.simulate_keystrokes("enter");
    b.cx.run_until_parked();
    assert_eq!(b.asked().len(), 3);
    b.answer(first.0, &["team-1".to_owned()]);
    assert!(b.has("team-2"), "an older answer never shows");
    let second = b.asked()[2].0;
    b.answer(second, &["team-10".to_owned()]);
    assert!(b.has("team-10") && !b.has("team-2"));
    // The same words again ask nothing.
    pause(b.cx);
    b.cx.simulate_input("x");
    b.cx.simulate_keystrokes("backspace");
    pause(b.cx);
    assert_eq!(b.asked().len(), 3);
}

#[gpui::test]
fn words_too_long_are_said_and_never_sent(cx: &mut TestAppContext) {
    let mut b = browser(&names(3), cx);
    b.focus_field();
    b.cx.simulate_input(&"a".repeat(BROWSE_QUERY_MAX + 1));
    pause(b.cx);
    b.cx.simulate_keystrokes("enter");
    b.cx.run_until_parked();
    assert_eq!(b.asked().len(), 1);
    assert!(outline(b.cx).contains(BROWSE_QUERY_TOO_LONG));
    assert!(b.has("team-0"), "the rows stay");
    b.cx.simulate_keystrokes("backspace");
    pause(b.cx);
    assert_eq!(b.asked().len(), 2);
    assert!(!outline(b.cx).contains(BROWSE_QUERY_TOO_LONG));
    // It fails: said, with Try again, which asks at once.
    let error = BackendError::Api(ApiError::new(ErrorCode::Forbidden, "Not here."));
    let asked = b.asked()[1].0;
    b.server.say(Event::Reply(asked, Err(error)));
    poke(&b.session, b.cx);
    press("Try again", b.cx);
    assert_eq!(b.asked().len(), 3);
}

#[gpui::test]
fn going_back_to_an_answered_search_takes_the_error_away(cx: &mut TestAppContext) {
    let mut b = browser(&names(3), cx);
    b.focus_field();
    b.cx.simulate_input("x");
    pause(b.cx);
    let error = BackendError::Api(ApiError::new(ErrorCode::Forbidden, "Not here."));
    let asked = b.asked()[1].0;
    b.server.say(Event::Reply(asked, Err(error)));
    poke(&b.session, b.cx);
    assert!(outline(b.cx).contains("Not here."));
    // The field says what the list answered before: it shows again, with nothing asked.
    b.cx.simulate_keystrokes("backspace");
    pause(b.cx);
    assert!(!outline(b.cx).contains("Not here."), "{}", outline(b.cx));
    assert!(b.has("team-2"));
    assert_eq!(b.asked().len(), 2);
}

#[gpui::test]
fn the_keyboards_row_scrolls_into_view_and_the_rest_is_said(cx: &mut TestAppContext) {
    let mut b = browser(&names(240), cx);
    assert!(outline(b.cx).contains(&words::browse_rest(200, 240)));
    b.focus_field();
    b.cx.simulate_keystrokes("down end");
    b.cx.run_until_parked();
    let tree = snapshot(b.cx);
    let row = find(&tree, "ListBoxOption", |l| l.starts_with("team-199,")).expect("listed");
    assert!(row.focused);
    let bounds = b.cx.debug_bounds("browse-row-199").expect("drawn");
    assert!(
        bounds.top() > px(0.0) && bounds.bottom() <= px(600.0),
        "{bounds:?}"
    );
}
