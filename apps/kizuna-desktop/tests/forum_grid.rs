//! A long forum's grid (G61, G62), headless: ↑ ↓ move a row and stay in their column, and in a
//! compact window, one card to a row, a card; the card the keyboard goes to is on screen; only
//! the cards near the screen are drawn, however many are loaded; pages past 200 posts load near
//! the end, by the wheel or the keys, and neither they, a post made meanwhile, nor the first card
//! on screen being pinned or filtered out move the rest; a page that failed is asked for again only by Try again; a first page that doesn't
//! fill the screen asks for the next by itself.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use std::collections::HashSet;

use forum_world::{
    answer, fetch, fetches, focused, ideas_window_on, labelled, numbered, page_of, tab_to, tag_id,
    to_main,
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{ApiError, BackendError, ErrorCode, ForumPostUpdated};
use kizuna_desktop::shell::Shell;
use kizuna_feature_forum::ForumScreen;
use kizuna_feature_forum::names::{BLANK_VIEW, CARD_VIEW};
use kizuna_session::{Event, Push, RenderCounts, Session};
use support::{TestServer, poke, snapshot};

fn screen(shell: &Entity<Shell>, cx: &VisualTestContext) -> Entity<ForumScreen> {
    shell.read_with(cx, |s, cx| s.forum_screen(cx)).unwrap()
}

/// Focus on the first card.
fn focus_cards(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    to_main(shell, cx);
    tab_to("option:Post number 0", cx);
}

fn press(keys: &str, cx: &mut VisualTestContext) -> Option<String> {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    focused(cx)
}

/// The wheel over the cards, `down` pixels.
fn wheel(down: f32, cx: &mut VisualTestContext) {
    let middle = cx.update(|window, _| window.viewport_size()) / 2.0;
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(middle.width, middle.height),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-down))),
        ..Default::default()
    });
    cx.run_until_parked();
}

/// Answers the page asked for last with the 50 posts after `loaded`, of `total`.
fn next_page(
    loaded: i64,
    total: i64,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let to = (loaded + 50).min(total);
    answer(server, session, page_of(loaded..to, to < total), cx);
}

#[gpui::test]
fn the_arrows_move_by_row_and_by_card(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = ideas_window_on(page_of(0..31, false), cx);
    focus_cards(&shell, cx);
    let at = |n: i64| Some(format!("option:Post number {n}"));
    assert_eq!(press("down", cx), at(2), "a row down");
    assert_eq!(press("right", cx), at(3));
    assert_eq!(press("down", cx), at(5), "in its column");
    assert_eq!(press("up", cx), at(3));
    assert_eq!(press("left", cx), at(2));
    assert_eq!(press("up", cx), at(0));
    assert_eq!(press("up", cx), at(0), "no row above");
    assert_eq!(press("end", cx), at(30));
    let grid = screen(&shell, cx);
    assert!(grid.read_with(cx, |s, _| s.card_shown(30)), "on screen");
    assert_eq!(press("home", cx), at(0));
    assert!(grid.read_with(cx, |s, _| s.card_shown(0)));
    // Every step down keeps its card on screen.
    for n in 1..15 {
        assert_eq!(press("down", cx), at(n * 2));
        let place = usize::try_from(n * 2).unwrap();
        assert!(
            grid.read_with(cx, |s, _| s.card_shown(place)),
            "post {place} is on screen"
        );
    }

    // A compact window: one card to a row, the one with focus still there.
    cx.simulate_resize(size(px(560.0), px(900.0)));
    cx.run_until_parked();
    assert_eq!(focused(cx), at(28), "focus stays on its card");
    assert_eq!(press("up", cx), at(27), "a card up");
    assert!(grid.read_with(cx, |s, _| s.card_shown(27)));
}

#[gpui::test]
fn only_cards_near_the_screen_are_drawn(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = ideas_window_on(page_of(0..50, false), cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    let grid = screen(&shell, cx);
    grid.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let drawn = counts.since(&before);
    let cards = drawn.get(CARD_VIEW).copied().unwrap_or_default();
    assert!(
        (1..40).contains(&cards),
        "of 50 cards, those near: {drawn:?}"
    );
}

#[gpui::test]
fn pages_past_two_hundred_load_near_the_end_and_nothing_jumps(cx: &mut TestAppContext) {
    const TOTAL: i64 = 420;
    let (shell, server, session, cx) = ideas_window_on(page_of(0..50, true), cx);
    let grid = screen(&shell, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    let mut answered: HashSet<_> = fetches(&server).into_iter().collect();
    assert_eq!(answered.len(), 1, "a full screen asks for no more");
    let mut loaded = 50;
    for _ in 0..600 {
        wheel(120.0, cx);
        let asked = fetches(&server);
        let new: Vec<_> = asked.iter().filter(|a| !answered.contains(a)).collect();
        assert!(new.len() <= 1, "one page at a time");
        if new.is_empty() {
            continue;
        }
        answered.extend(asked);
        let on_screen = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
        next_page(loaded, TOTAL, &server, &session, cx);
        loaded += 50;
        assert_eq!(
            grid.read_with(cx, |s, _| s.first_on_screen()),
            Some(on_screen),
            "the page went on the end"
        );
    }
    assert_eq!(answered.len(), 9, "every page, once each");
    let total = grid.read_with(cx, |s, _| s.model().cards.total);
    assert_eq!(total, usize::try_from(TOTAL).unwrap());
    assert!(
        grid.read_with(cx, |s, _| s.card_shown(419)),
        "the last post is reached"
    );
    let drawn = counts.since(&before);
    assert!(
        !drawn.contains_key(BLANK_VIEW),
        "a card drew blank on the way: {drawn:?}"
    );
}

#[gpui::test]
fn a_post_made_above_moves_nothing_on_screen(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(page_of(1..51, false), cx);
    let grid = screen(&shell, cx);
    let post = |n: i64| Event::Pushed(Push::ForumPostCreated(Box::new(numbered(n))));

    // At the very top it takes its place in view.
    server.say(post(0));
    poke(&session, cx);
    let (first, _) = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    assert_eq!(first, numbered(0).thread.id, "the newest first");

    // Scrolled down, two more come (a whole row) and what is on screen stays.
    for _ in 0..8 {
        wheel(120.0, cx);
    }
    let on_screen = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    assert_ne!(on_screen.0, first);
    server.say(post(-1));
    server.say(post(-2));
    poke(&session, cx);
    let now = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    assert_eq!(now, on_screen);
}

#[gpui::test]
fn a_failed_page_waits_for_try_again(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(page_of(0..50, true), cx);
    focus_cards(&shell, cx);
    assert_eq!(press("end", cx).as_deref(), Some("option:Post number 49"));
    assert_eq!(fetches(&server).len(), 2, "the next page went");
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "No.").into();
    server.say(Event::Reply(fetch(&server).unwrap(), Err(refused)));
    poke(&session, cx);
    assert!(labelled(&snapshot(cx), |l| l == "Couldn't load more posts."));

    // Moving about near the end, by the keys or the wheel, asks for nothing more.
    for keys in ["up", "down", "home", "end"] {
        press(keys, cx);
    }
    for _ in 0..6 {
        wheel(-240.0, cx);
        wheel(480.0, cx);
    }
    assert_eq!(fetches(&server).len(), 2, "not asked again");

    support::admin::press("Try again", cx);
    assert_eq!(fetches(&server).len(), 3, "Try again asks");
    next_page(50, 80, &server, &session, cx);
    let grid = screen(&shell, cx);
    assert_eq!(grid.read_with(cx, |s, _| s.model().cards.total), 80);
    assert!(!labelled(&snapshot(cx), |l| l == "Couldn't load more posts."));
}

#[gpui::test]
fn a_page_that_leaves_room_asks_for_the_next_by_itself(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(page_of(0..4, true), cx);
    assert_eq!(fetches(&server).len(), 2, "four cards leave room");
    answer(&server, &session, page_of(4..60, true), cx);
    assert_eq!(fetches(&server).len(), 2, "a full screen waits");
    let grid = screen(&shell, cx);
    assert_eq!(grid.read_with(cx, |s, _| s.model().cards.total), 60);
}

/// Scrolled to the middle of 50 posts tagged Bug: the grid, its first card on screen (its
/// place), and where the next one is drawn.
fn scrolled(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) -> (Entity<ForumScreen>, usize, gpui::Bounds<gpui::Pixels>) {
    let grid = screen(shell, cx);
    for _ in 0..8 {
        wheel(120.0, cx);
    }
    let (first, _) = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    let at = (0..50)
        .position(|n| numbered(n).thread.id == first)
        .unwrap();
    assert!(at > 2, "scrolled down: {at}");
    (grid, at, card_bounds(at + 1, cx))
}

fn card_bounds(at: usize, cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    let name: &'static str = Box::leak(format!("forum-card-{at}").into_boxed_str());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds(name).expect("drawn")
}

/// Post `at` changed: pinned, or without its tag.
fn changed(at: usize, pinned: bool) -> Event {
    let post = numbered(i64::try_from(at).unwrap());
    Event::Pushed(Push::ForumPostUpdated(ForumPostUpdated {
        forum: post.thread.channel,
        post: post.thread.id,
        title: post.title,
        tags: if pinned {
            vec![tag_id("Bug")]
        } else {
            Vec::new()
        },
        pinned_at_ms: pinned.then_some(1),
    }))
}

fn tagged() -> kizuna_client_core::backend::ForumPage {
    let mut page = page_of(0..50, false);
    for post in &mut page.posts {
        post.tags = vec![tag_id("Bug")];
    }
    page
}

#[gpui::test]
fn pinning_the_first_card_on_screen_moves_no_other(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(tagged(), cx);
    let (_grid, at, next) = scrolled(&shell, cx);
    server.say(changed(at, true));
    poke(&session, cx);
    // It went to the top: the card after it is in the same place still, on screen too.
    assert_eq!(card_bounds(at + 1, cx), next);
}

#[gpui::test]
fn filtering_out_the_first_card_on_screen_keeps_the_rest_there(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(tagged(), cx);
    let grid = screen(&shell, cx);
    grid.update(cx, |s, cx| s.toggle_tag(tag_id("Bug"), cx));
    answer(&server, &session, tagged(), cx);
    let (grid, at, next) = scrolled(&shell, cx);
    server.say(changed(at, false));
    poke(&session, cx);
    // The next card takes its place, in the same row.
    let (first, _) = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    assert_eq!(
        first,
        numbered(i64::try_from(at).unwrap() + 1).thread.id,
        "the card after it"
    );
    assert_eq!(card_bounds(at, cx).top(), next.top());
}

#[gpui::test]
fn with_every_card_on_screen_gone_the_grid_keeps_its_row(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window_on(tagged(), cx);
    let grid = screen(&shell, cx);
    grid.update(cx, |s, cx| s.toggle_tag(tag_id("Bug"), cx));
    answer(&server, &session, tagged(), cx);
    let (grid, at, _) = scrolled(&shell, cx);
    for gone in at..at + 20 {
        server.say(changed(gone, false));
    }
    poke(&session, cx);
    let (first, _) = grid.read_with(cx, |s, _| s.first_on_screen()).unwrap();
    let after = numbered(i64::try_from(at).unwrap() + 20).thread.id;
    assert_eq!(first, after, "what comes after them, not the top");
}
