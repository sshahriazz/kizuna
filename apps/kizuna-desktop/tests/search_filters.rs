//! The search overlay's typing, filters and recent searches, and the keyboard's place in both
//! overlays, live and headless: typing is one search once it pauses, an older answer never
//! replaces a newer one, and half a filter asks nothing; the From picker finds people (one
//! request a pause) and writes its word, the In picker offers the channels; Date's menu and its
//! calendar; the toggles, "Mentions me" coming soon, More filters and Clear filters; the recent
//! searches with nothing typed; and ↓ past the panel's edge scrolls the row there into view
//! with the field staying put.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{Body, MessageHit, MessageMatches, PersonFound};
use kizuna_client_view::search::words;
use kizuna_feature_search::{SearchHost, SearchView};
use kizuna_session::{
    ChatMessage, Command, CommandId, Event, IdentityCommand, IdentityReply, Intent, MessageKind,
    MessagingCommand, MessagingReply, Profile, Push, Reply, Session,
};
use support::admin::pause;
use support::world::{channel, id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot};

struct Overlay<'a> {
    server: TestServer,
    session: Entity<Session>,
    host: Entity<SearchHost>,
    view: Entity<SearchView>,
    cx: &'a mut VisualTestContext,
}

/// The search overlay open over a window that knows Mateo.
fn overlay(cx: &mut TestAppContext) -> Overlay<'_> {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let mateo = Profile::new(id("mateo"), "mateo", "Mateo");
    server.say(Event::Pushed(Push::ProfileUpdated(mateo)));
    poke(&session, cx);
    let host = shell(&view, cx).read_with(cx, |s, _| s.search().clone());
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    let view = host
        .read_with(cx, |h, _| h.search().cloned())
        .expect("⌘F opens the overlay");
    Overlay {
        server,
        session,
        host,
        view,
        cx,
    }
}

impl Overlay<'_> {
    /// Every search asked for, as its words.
    fn asked(&self) -> Vec<(CommandId, String)> {
        let search =
            |c: &Command| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_)));
        self.server
            .all_sent(search)
            .into_iter()
            .filter_map(|id| match self.server.command(id) {
                Some(Command::Messaging(MessagingCommand::SearchMessages(q))) => {
                    Some((id, q.query))
                }
                _ => None,
            })
            .collect()
    }

    fn words(&self) -> Vec<String> {
        self.asked().into_iter().map(|(_, words)| words).collect()
    }

    /// The server finds `n` messages for `asked`.
    fn answer(&mut self, asked: CommandId, n: usize) {
        self.answer_page(asked, n, None);
    }

    /// The same, with `next` as the next page's cursor.
    fn answer_page(&mut self, asked: CommandId, n: usize, next: Option<&str>) {
        let hits = (0..n)
            .map(|i| MessageHit {
                message: ChatMessage::new(
                    id("general"),
                    id(&format!("m{i}")),
                    u64::try_from(i).unwrap() + 1,
                    id("mateo"),
                    MessageKind::Text(Body::plain("rail")),
                    NOW_MS,
                ),
                snippet: format!("rail {i}"),
                highlights: vec![(0, 4)],
                channel: id("general"),
            })
            .collect();
        self.server.say(Event::Reply(
            asked,
            Ok(Reply::Messaging(MessagingReply::Matches(MessageMatches {
                hits,
                next_cursor: next.map(str::to_owned),
            }))),
        ));
        poke(&self.session, self.cx);
    }

    fn text(&mut self) -> String {
        self.view
            .read_with(self.cx, |v, _| v.search().text().to_owned())
    }

    fn hits(&mut self) -> usize {
        self.view.read_with(self.cx, |v, _| v.search().hits().len())
    }

    /// Presses the button heard as `name`.
    fn press(&mut self, name: &str) {
        support::admin::press(name, self.cx);
    }

    /// Goes down the open menu to `name` and picks it.
    fn pick(&mut self, role: &str, name: &str) {
        for _ in 0..20 {
            let tree = snapshot(self.cx);
            if find(&tree, role, |l| l == name).is_some_and(|n| n.focused) {
                return activate(self.cx, "enter");
            }
            self.cx.simulate_keystrokes("down");
        }
        panic!("{name}:\n{}", support::admin::outline(self.cx));
    }

    fn has(&mut self, role: &str, name: &str) -> bool {
        find(&snapshot(self.cx), role, |l| l == name).is_some()
    }
}

#[gpui::test]
fn typing_is_one_search_a_pause_and_only_the_latest_answer_shows(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.cx.simulate_input("rail");
    assert!(o.words().is_empty(), "the typing goes on");
    pause(o.cx);
    assert_eq!(o.words(), ["rail"], "one for the word");
    let first = o.asked()[0].0;
    // More words and Enter before its answer: the older answer is dropped (typing alone waits
    // for it: `tests/search_pace.rs`).
    o.cx.simulate_input(" spacing");
    pause(o.cx);
    assert_eq!(o.words(), ["rail"]);
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    assert_eq!(o.words(), ["rail", "rail spacing"]);
    o.answer(first, 3);
    assert_eq!(o.hits(), 0, "an older answer never shows");
    let second = o.asked()[1].0;
    o.answer(second, 2);
    assert_eq!(o.hits(), 2);
    // Half a filter is no search, and nothing is said about it; the results stay.
    o.cx.simulate_input(" from:");
    pause(o.cx);
    assert_eq!(o.words().len(), 2);
    assert_eq!(o.hits(), 2);
    let problem = |v: &SearchView| v.search().problem().map(str::to_owned);
    assert_eq!(o.view.read_with(o.cx, |v, _| problem(v)), None);
    // Esc empties the field: no results, and nothing asked.
    o.cx.simulate_keystrokes("escape");
    pause(o.cx);
    assert_eq!(o.hits(), 0);
    assert_eq!(o.words().len(), 2);
}

fn people(command: &Command) -> bool {
    matches!(
        command,
        Command::Identity(IdentityCommand::SearchPeople { .. })
    )
}

#[gpui::test]
fn the_from_picker_finds_people_and_writes_its_word(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.cx.simulate_input("rail");
    pause(o.cx);
    o.press("From: Anyone");
    let tree = snapshot(o.cx);
    let picker = find(&tree, "Dialog", |l| l == words::PICK_PERSON).expect("the picker");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("search-from-picker", &picker.outline());

    // One request for the word, once the typing pauses.
    o.cx.simulate_input("mei");
    o.cx.run_until_parked();
    assert!(o.server.sent(people).is_none(), "the typing goes on");
    pause(o.cx);
    let asked = o.server.all_sent(people);
    assert_eq!(asked.len(), 1);
    // A newer word: the older answer is dropped.
    o.cx.simulate_input("l");
    pause(o.cx);
    let found = |handle: &str, name: &str| PersonFound {
        profile: Profile::new(id(handle), handle, name),
        member: true,
        invited: false,
    };
    let answer = |o: &mut Overlay<'_>, id, found| {
        let reply = Reply::Identity(IdentityReply::People(found));
        o.server.say(Event::Reply(id, Ok(reply)));
        poke(&o.session, o.cx);
    };
    answer(&mut o, asked[0], vec![found("mei", "Mei Chen")]);
    assert!(!o.has("ListBoxOption", "Mei Chen, @mei"), "older");
    let newest = o.server.sent(people).unwrap();
    answer(&mut o, newest, vec![found("meilin", "Mei Lin")]);
    assert!(o.has("ListBoxOption", "Mei Lin, @meilin"));

    // Enter picks: the word is in the field, searched at once, focus back there.
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    assert_eq!(o.text(), "rail from:@meilin");
    assert_eq!(o.words(), ["rail", "rail from:@meilin"]);
    assert!(o.has("Button", "From: Mei Lin"), "the chip says whom");
    assert!(o.view.read_with(o.cx, |v, _| v.picker().is_none()));
    o.cx.simulate_input("x");
    assert_eq!(o.text(), "rail from:@meilinx", "focus is in the field");
}

#[gpui::test]
fn the_in_picker_offers_the_channels_by_keyboard(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.press("In: Any channel");
    o.cx.simulate_input("des");
    o.cx.run_until_parked();
    assert!(o.has("ListBoxOption", "design, acme"));
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    assert_eq!(o.text(), "in:#design");
    assert_eq!(o.words(), ["in:#design"], "a filter alone is a search");
    // Any channel takes it out again.
    o.press("In: #design");
    o.cx.simulate_keystrokes("up enter");
    o.cx.run_until_parked();
    assert_eq!(o.text(), "");
    // Esc closes a picker, and only it.
    o.press("In: Any channel");
    o.cx.simulate_keystrokes("escape");
    o.cx.run_until_parked();
    assert!(o.view.read_with(o.cx, |v, _| v.picker().is_none()));
    assert!(o.host.read_with(o.cx, |h, _| h.search().is_some()));
}

#[gpui::test]
fn dates_toggles_and_the_rest_write_their_words(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.press("Date: Any time");
    o.pick("MenuItemRadio", words::TODAY);
    let today = o.text();
    assert!(today.starts_with("after:"), "{today}");
    assert!(o.has("Button", "Date: Today"));
    // Before a day takes its place: the calendar, on its grid; Enter picks the day there.
    o.press("Date: Today");
    o.pick("MenuItemRadio", words::BEFORE_A_DAY);
    assert!(o.has("Dialog", words::BEFORE_A_DAY));
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    let text = o.text();
    assert!(text.starts_with("before:"), "one range at a time: {text}");
    o.press(words::HAS_LINK);
    o.press(words::HAS_IMAGE);
    assert!(o.text().ends_with("has:link has:image"), "{}", o.text());

    // Mentions me waits for the server, in its place.
    assert!(!support::admin::usable("Button", words::MENTIONS_ME, o.cx));

    o.press(words::MORE_FILTERS);
    o.pick("MenuItemCheckBox", words::HAS_PIN);
    assert!(o.text().ends_with("has:pin"));
    // Nothing found: Clear filters, in place.
    let (last, _) = o.asked().pop().unwrap();
    o.answer(last, 0);
    assert!(o.has("Button", words::CLEAR_FILTERS));
    o.press(words::CLEAR_FILTERS);
    assert_eq!(o.text(), "");
}

#[gpui::test]
fn recent_searches_show_with_nothing_typed_and_search_again(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    assert!(!o.has("Group", words::RECENT_SEARCHES), "none yet");
    // Typing alone isn't kept; Enter keeps.
    o.cx.simulate_input("rai");
    pause(o.cx);
    o.cx.simulate_input("l");
    pause(o.cx);
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    o.session.update(o.cx, |s, cx| {
        s.handle(
            Intent::RememberSearch {
                words: "from:@mateo".into(),
            },
            cx,
        );
    });
    o.cx.simulate_keystrokes("escape");
    o.cx.run_until_parked();
    let tree = snapshot(o.cx);
    let dialog = find(&tree, "Dialog", |l| l == words::SEARCH).unwrap();
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("search-start", &dialog.outline());
    assert!(!o.has("Button", "rai"));
    let before = o.words().len();
    o.press("rail");
    assert_eq!(o.text(), "rail");
    assert_eq!(o.words().len(), before + 1, "searched at once");
}

#[gpui::test]
fn the_keyboards_result_scrolls_into_view_under_the_field(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.cx.simulate_input("rail");
    o.cx.simulate_keystrokes("enter");
    o.cx.run_until_parked();
    let (asked, _) = o.asked().pop().unwrap();
    o.answer(asked, 40);
    let field = o.cx.debug_bounds("search-filter-0").expect("the chips");
    for _ in 0..39 {
        o.cx.simulate_keystrokes("down");
    }
    o.cx.run_until_parked();
    let row = o.cx.debug_bounds("search-result-39").expect("drawn");
    assert!(
        row.bottom() <= px(1000.0) && row.top() > field.bottom(),
        "the row is in the window, under the field: {row:?}"
    );
    assert_eq!(o.cx.debug_bounds("search-filter-0"), Some(field), "stays");
    activate(o.cx, "enter");
    assert!(
        o.host.read_with(o.cx, |h, _| h.search().is_none()),
        "opened"
    );
}

#[gpui::test]
fn more_results_is_reached_by_tab_and_gives_focus_back(cx: &mut TestAppContext) {
    let mut o = overlay(cx);
    o.cx.simulate_input("rail");
    pause(o.cx);
    let (asked, _) = o.asked().pop().unwrap();
    o.answer_page(asked, 3, Some("next"));
    o.press(words::MORE_RESULTS);
    assert_eq!(o.words(), ["rail", "rail"], "the next page");
    let (asked, _) = o.asked().pop().unwrap();
    o.answer(asked, 2);
    o.cx.run_until_parked();
    assert!(!o.has("Button", words::MORE_RESULTS), "no more");
    o.cx.simulate_input("s");
    assert_eq!(o.text(), "rails", "focus is back in the field");
}

#[gpui::test]
fn the_switchers_place_scrolls_into_view(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1200.0), px(500.0)));
    for n in 0..10 {
        let mut new = channel("acme", &format!("dev-{n}"), 10 + n);
        new.joined = true;
        server.say(Event::Pushed(Push::ChannelCreated(new)));
    }
    poke(&session, cx);
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    cx.simulate_input("dev");
    cx.run_until_parked();
    for _ in 0..9 {
        cx.simulate_keystrokes("down");
    }
    cx.run_until_parked();
    let host = shell(&view, cx).read_with(cx, |s, _| s.search().clone());
    let switcher = host.read_with(cx, |h, _| h.switcher().cloned()).unwrap();
    assert_eq!(switcher.read_with(cx, |s, _| s.current()), 9);
    let row = cx.debug_bounds("switcher-row-9").expect("drawn");
    let hints = cx.debug_bounds("switcher-row-0").expect("drawn");
    assert!(hints.top() < row.top());
    assert!(row.bottom() <= px(500.0), "{row:?}");
}
