//! Search as you type stays under the server's limit (one search a second, five at once),
//! headless: slow typing asks about once a second, one search at a time, and ends on the
//! field's words; Enter asks at once; a search the server refused for going too fast isn't
//! asked again once another took its place.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, MessageHit, MessageMatches};
use kizuna_feature_search::SearchView;
use kizuna_session::{
    ApiError, ChatMessage, Command, CommandId, ErrorCode, Event, MessageKind, MessagingCommand,
    MessagingReply, Reply, Session,
};
use support::admin::pause;
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, poke, wait};

struct Overlay<'a> {
    server: TestServer,
    session: Entity<Session>,
    view: Entity<SearchView>,
    cx: &'a mut VisualTestContext,
}

fn overlay(cx: &mut TestAppContext) -> Overlay<'_> {
    let (view, server, session, cx) = shell_window(cx);
    let host = shell(&view, cx).read_with(cx, |s, _| s.search().clone());
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    let view = host
        .read_with(cx, |h, _| h.search().cloned())
        .expect("⌘F opens the overlay");
    Overlay {
        server,
        session,
        view,
        cx,
    }
}

impl Overlay<'_> {
    /// Every search that went, with its words.
    fn asked(&self) -> Vec<(CommandId, String)> {
        let search =
            |c: &Command| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_)));
        let sent = self.server.all_sent(search);
        sent.into_iter()
            .map(|id| match self.server.command(id) {
                Some(Command::Messaging(MessagingCommand::SearchMessages(q))) => (id, q.query),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn words(&self) -> Vec<String> {
        self.asked().into_iter().map(|(_, words)| words).collect()
    }

    /// One message, found by the search `asked`, saying its words.
    fn answer(&mut self, (asked, words): &(CommandId, String)) {
        let hit = MessageHit {
            message: ChatMessage::new(
                id("general"),
                id("m"),
                1,
                id("mateo"),
                MessageKind::Text(Body::plain(words)),
                NOW_MS,
            ),
            snippet: words.clone(),
            highlights: Vec::new(),
            channel: id("general"),
        };
        let found = MessageMatches {
            hits: vec![hit],
            next_cursor: None,
        };
        let reply = Ok(Reply::Messaging(MessagingReply::Matches(found)));
        self.server.say(Event::Reply(*asked, reply));
        poke(&self.session, self.cx);
    }

    /// The words of the results that show.
    fn shown(&self) -> Vec<String> {
        self.view.read_with(self.cx, |v, _| {
            v.search()
                .hits()
                .iter()
                .map(|h| h.snippet.clone())
                .collect()
        })
    }
}

#[gpui::test]
fn slow_typing_asks_about_once_a_second(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    let mut answered = 0;
    // 12 letters, 300 ms apart (past the typing's pause each time); each search is answered
    // before the next letter.
    for letter in "searchlights".chars() {
        o.cx.simulate_input(&letter.to_string());
        wait(Duration::from_millis(300), o.cx);
        let asked = o.asked();
        assert!(
            asked.len() <= answered + 1,
            "one at a time: {:?}",
            o.words()
        );
        for one in &asked[answered..] {
            o.answer(one);
        }
        answered = asked.len();
    }
    // 3.6 s of typing: the first at once, then one a second.
    assert!((2..=4).contains(&answered), "{:?}", o.words());
    wait(Duration::from_secs(1), o.cx);
    let asked = o.asked();
    assert!(asked.len() <= 5, "{:?}", o.words());
    let last = asked.last().unwrap();
    assert_eq!(last.1, "searchlights", "it ends on the field's words");
    o.answer(last);
    assert_eq!(o.shown(), ["searchlights"]);
    wait(Duration::from_secs(5), o.cx);
    assert_eq!(o.asked().len(), asked.len(), "and asks no more");
}

#[gpui::test]
fn the_next_search_waits_for_the_one_on_its_way(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.cx.simulate_input("rail");
    pause(o.cx);
    let first = o.asked()[0].clone();
    // It is slow: nothing more goes, however long it takes and whatever is typed.
    for letter in " spacing".chars() {
        o.cx.simulate_input(&letter.to_string());
        wait(Duration::from_millis(400), o.cx);
    }
    assert_eq!(o.words(), ["rail"]);
    // Its answer shows, and the field as it is now is asked for.
    o.answer(&first);
    assert_eq!(o.shown(), ["rail"]);
    assert_eq!(o.words(), ["rail", "rail spacing"]);
    // Enter doesn't wait; the search it takes the place of never shows.
    o.cx.simulate_input("s");
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    assert_eq!(o.words(), ["rail", "rail spacing", "rail spacings"]);
    let asked = o.asked();
    o.answer(&asked[2]);
    o.answer(&asked[1]);
    assert_eq!(o.shown(), ["rail spacings"]);
}

#[gpui::test]
fn a_replaced_search_leaves_the_queue(cx: &mut TestAppContext) {
    let o = overlay(cx);
    o.cx.simulate_input("rail");
    pause(o.cx);
    let refused = ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(Duration::from_millis(1_000));
    let first = o.asked()[0].0;
    o.server.say(Event::Reply(first, Err(refused.into())));
    poke(&o.session, o.cx);
    o.cx.simulate_input("s");
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    wait(Duration::from_secs(2), o.cx);
    poke(&o.session, o.cx);
    assert!(!o.server.sent_again(first), "another took its place");
    assert_eq!(o.words(), ["rail", "rails"]);
}
