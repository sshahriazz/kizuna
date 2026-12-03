//! The DM list, the people picker and the forum grid, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Context, Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, Render, TestAppContext,
    VisualTestContext, Window,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::focus;

use super::*;

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map_or_else(|| "nothing".into(), |n| n.to_string())
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

/// Shift-Tab (the shell's root moves focus; these views stand alone).
fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn open<V: Render + Focusable>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(kizuna_ui_kit::init);
    let (view, cx) = cx.add_window_view(build);
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

fn events<V: EventEmitter<E>, E: Clone + 'static>(
    view: &Entity<V>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<E>>>, gpui::Subscription) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let sub =
        cx.update(|_, cx| cx.subscribe(view, move |_, e: &E, _| log.borrow_mut().push(e.clone())));
    (seen, sub)
}

#[gpui::test]
fn the_dm_list_finds_and_opens_conversations(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, DmList::new);
    let (seen, _sub) = events::<_, DmListEvent>(&view, cx);
    assert_eq!(focused(cx), "field:Find a conversation");
    assert!(view.read_with(cx, |v, _| v.shown().len()) >= mock::DMS.len());

    // ↓ from the field into the list; ↓ again; Enter opens.
    key(cx, "down");
    let first = view.read_with(cx, |v, _| mock::dm_title(v.shown()[0]));
    assert_eq!(focused(cx), format!("dm:{first}"));
    key(cx, "down");
    press(cx, "enter");
    let second = view.read_with(cx, |v, _| v.shown()[1].id);
    assert_eq!(*seen.borrow(), [DmListEvent::Open(second)]);

    // Typing filters; Enter in the field opens the first match.
    back(cx);
    assert_eq!(focused(cx), "field:Find a conversation");
    type_in(cx, "elena");
    let shown: Vec<&str> = view.read_with(cx, |v, _| v.shown().iter().map(|d| d.id).collect());
    assert_eq!(shown, ["dm-launch"]);
    key(cx, "enter");
    assert_eq!(seen.borrow().last(), Some(&DmListEvent::Open("dm-launch")));
    type_in(cx, "zzz");
    assert!(view.read_with(cx, |v, _| v.shown().is_empty()));
    assert!(cx.debug_bounds("conversations.dm-list:empty").is_some());
}

#[gpui::test]
fn the_picker_adds_people_by_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, NewDm::new);
    assert_eq!(focused(cx), "field:To");
    // Type, Enter: the first match is added and the search clears.
    type_in(cx, "mei");
    key(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.selected().to_vec()), ["mei"]);
    assert_eq!(
        view.read_with(cx, |v, _| v.summary()),
        "Opens your DM with Mei Chen."
    );
    // ↓ moves the highlight through everyone; Enter adds them too.
    key(cx, "down");
    let second = view.read_with(cx, |v, _| v.active()).unwrap();
    key(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.selected().len()), 2);
    assert!(
        view.read_with(cx, |v, _| v.summary())
            .starts_with("Starts a group with Mei and")
    );
    // Enter on someone added takes them off.
    key(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.selected().to_vec()), ["mei"]);
    assert_ne!(second, "mei");
    // Chips are buttons that remove: Shift-Tab reaches one.
    key(cx, "shift-tab");
    assert_eq!(focused(cx), "button:Remove Mei Chen");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.selected().is_empty()));
    assert_eq!(focused(cx), "field:To", "back to typing");
}

#[gpui::test]
fn the_forum_filters_by_tag_sorts_and_opens_posts(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |_, cx| ForumGrid::new(cx));
    let (seen, _sub) = events::<_, ForumEvent>(&view, cx);
    let titles = |cx: &mut VisualTestContext| -> Vec<&'static str> {
        view.read_with(cx, |v, _| v.posts().iter().map(|p| p.title).collect())
    };
    assert_eq!(titles(cx).len(), mock::FORUM_POSTS.len());
    assert_eq!(titles(cx)[0], "How to post an idea", "pinned first");
    assert_eq!(
        titles(cx)[1],
        "Search as you type in big workspaces",
        "then latest activity"
    );

    // Arrows move through the grid; Enter opens.
    assert_eq!(focused(cx), "post:How to post an idea");
    key(cx, "right");
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [ForumEvent::Open("post-search-speed")]);

    // A tag filters.
    view.update(cx, |v, cx| v.toggle_tag("Mobile", cx));
    assert!(view.read_with(cx, |v, _| {
        v.posts().iter().all(|p| p.tags.contains(&"Mobile"))
    }));
    assert_eq!(titles(cx).len(), 2);

    // The sort menu, by keyboard.
    view.update(cx, |v, cx| v.clear_tags(cx));
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    back(cx);
    assert_eq!(focused(cx), "button:Sort: Latest activity");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.sort()), Sort::Votes);
    assert_eq!(
        titles(cx)[1],
        "Search as you type in big workspaces",
        "41 votes"
    );
    assert_eq!(
        focused(cx),
        "button:Sort: Most votes",
        "focus back on the button"
    );
}
