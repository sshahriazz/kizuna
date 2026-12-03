//! Member list, profiles, status and presence, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, Render,
    TestAppContext, VisualTestContext, Window,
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

/// Tab (the shell's root moves focus; these views stand alone).
fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

fn open<V: Render + Focusable>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        init(cx);
    });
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

#[test]
fn local_times_compare_with_yours() {
    let priya = mock::person_by_id("priya");
    assert_eq!(
        local_time(priya),
        ("15:50".to_owned(), "4½ hours ahead of you".to_owned())
    );
    let mateo = mock::person_by_id("mateo");
    assert_eq!(
        local_time(mateo),
        ("07:20".to_owned(), "4 hours behind you".to_owned())
    );
    assert_eq!(
        local_time(mock::person_by_id("lukas")).1,
        "same time as you"
    );
    assert_eq!(members::thousands(1_284), "1,284");
    assert_eq!(members::thousands(42), "42");
}

#[gpui::test]
fn the_member_list_groups_by_role_and_loads_as_you_go(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |w, cx| MemberList::new("general", w, cx));
    let (seen, _sub) = events::<_, MemberListEvent>(&view, cx);
    assert_eq!(view.read_with(cx, |v, _| v.total()), 1_284);
    assert_eq!(view.read_with(cx, |v, _| v.loaded()), PAGE);
    let groups = view.read_with(cx, |v, _| v.groups());
    assert_eq!(
        groups[..4],
        [
            "Owner — 1",
            "Admins — 2",
            "Moderators — 2",
            "Members — 1,246"
        ]
    );
    assert!(
        cx.debug_bounds("members-more").is_none(),
        "not on screen yet"
    );
    assert_eq!(focused(cx), "list:Members");
    assert_eq!(view.read_with(cx, |v, _| v.active()), Some("ada"));

    // ↓ skips the headings; End goes to the last loaded one, and the next
    // page comes.
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.active()), Some("elena"));
    key(cx, "end");
    assert!(
        view.read_with(cx, |v, _| v.loaded()) > PAGE,
        "the next page"
    );
    for _ in 0..20 {
        key(cx, "end");
    }
    assert_eq!(
        view.read_with(cx, |v, _| v.loaded()),
        1_284,
        "all of them, in time"
    );
    let last = view.read_with(cx, |v, _| v.active()).unwrap();
    assert_eq!(mock::person_by_id(last).role, "Guest");

    // Enter: their profile card.
    press(cx, "enter");
    assert!(matches!(seen.borrow().last(), Some(MemberListEvent::Profile(id, _)) if *id == last));

    // A search looks through everyone.
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "field:Find a member");
    cx.simulate_input("elena");
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.shown()), ["elena"]);
    assert_eq!(view.read_with(cx, |v, _| v.groups()), ["Admins — 1"]);
    key(cx, "enter");
    assert!(matches!(
        seen.borrow().last(),
        Some(MemberListEvent::Profile("elena", _))
    ));
    cx.simulate_input("zzz");
    cx.run_until_parked();
    assert!(cx.debug_bounds("people.members:empty").is_some());
}

#[gpui::test]
fn the_status_editor_fills_from_suggestions(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, StatusEditor::new);
    assert_eq!(focused(cx), "field:Status");
    let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.text(cx));
    assert_eq!(text(cx), "Heads down on the shell", "your status");
    assert_eq!(
        view.read_with(cx, |v, _| v.clear_after()),
        ClearAfter::Minutes(340)
    );
    assert_eq!(ClearAfter::Minutes(340).label(), "Until 17:00");

    // Tab, Tab: the suggestions; ↓ Enter picks "Commuting".
    tab(cx);
    assert_eq!(focused(cx), "button:Clear after: Until 17:00");
    tab(cx);
    assert_eq!(focused(cx), "preset:In a meeting");
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(text(cx), "Commuting");
    assert_eq!(view.read_with(cx, |v, _| v.emoji().to_string()), "🚌");
    assert_eq!(
        view.read_with(cx, |v, _| v.clear_after()),
        ClearAfter::Minutes(30)
    );
    assert_eq!(focused(cx), "field:Status", "back to the words");

    // "Clear after", by keyboard.
    tab(cx);
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.clear_after()),
        ClearAfter::ThisWeek
    );
    assert_eq!(focused(cx), "button:Clear after: This week");

    // The emoji menu.
    cx.update(|window, cx| {
        window.focus_prev(cx);
        window.focus_prev(cx);
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "button:Emoji: 🚌");
    press(cx, "enter");
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.emoji().to_string()), "💬");

    let (seen, _sub) = events::<_, StatusEditorEvent>(&view, cx);
    let field = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    key(cx, "enter");
    assert_eq!(*seen.borrow(), [StatusEditorEvent::Submit]);
    let draft = view.read_with(cx, |v, cx| v.draft(cx)).unwrap();
    assert_eq!(draft.text.as_ref(), "Commuting");
    assert_eq!(draft.clear.until().as_deref(), Some("until Sunday"));
}

#[gpui::test]
fn presence_and_status_are_picked(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        let items = presence_items(cx);
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_ref()).collect();
        assert_eq!(
            ids,
            [
                "status",
                "clear-status",
                "presence:online",
                "presence:idle",
                "presence:dnd",
                "presence:offline",
                "profile"
            ]
        );
        assert_eq!(items[2].checked, Some(true), "online");
        assert_eq!(items[0].label.as_ref(), "Edit status…");

        assert_eq!(pick("dnd:30", cx), Picked::Done);
        assert_eq!(me(cx).presence, mock::Presence::DoNotDisturb);
        let items = presence_items(cx);
        assert_eq!(items[4].checked, Some(true));
        assert_eq!(items[4].detail.as_deref(), Some("Until 11:50"));
        assert_eq!(
            presence_of(mock::person_by_id(mock::ME), cx),
            kizuna_ui_kit::avatar::Presence::DoNotDisturb
        );

        assert_eq!(pick("clear-status", cx), Picked::Done);
        assert!(me(cx).status.is_none());
        assert_eq!(presence_items(cx)[0].label.as_ref(), "Set a status…");
        assert_eq!(pick("status", cx), Picked::EditStatus);
        assert_eq!(pick("profile", cx), Picked::Profile);
        assert_eq!(pick("sign-out", cx), Picked::Other);
    });
}

#[gpui::test]
fn profiles_offer_a_message_or_your_status(cx: &mut TestAppContext) {
    let (card, cx) = open(cx, |_, cx| ProfileCard::new("priya", cx));
    let (seen, _sub) = events::<_, ProfileEvent>(&card, cx);
    assert_eq!(focused(cx), "button:Message");
    assert!(cx.debug_bounds("people.profile-card:populated").is_some());
    press(cx, "enter");
    tab(cx);
    assert_eq!(focused(cx), "button:View full profile");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [
            ProfileEvent::Message("priya"),
            ProfileEvent::FullProfile("priya")
        ]
    );
}

#[gpui::test]
fn the_full_profile_lists_shared_channels(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |_, cx| FullProfile::new(mock::ME, cx));
    let (seen, _sub) = events::<_, ProfileEvent>(&view, cx);
    assert_eq!(focused(cx), "button:Set a status");
    assert_eq!(
        view.read_with(cx, |v, _| v.shared_channels().len()),
        mock::channels().count(),
        "you are in all of yours"
    );
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [ProfileEvent::EditStatus]);
    assert!(cx.debug_bounds("people.profile:populated").is_some());

    let crowd = cx.update(|_, cx| cx.new(|cx| FullProfile::new("m-5", cx)));
    let shared: Vec<&str> = crowd.read_with(cx, |v, _| {
        v.shared_channels().iter().map(|c| c.id).collect()
    });
    assert_eq!(
        shared,
        ["announcements", "general", "ideas", "music", "random"]
    );
}
