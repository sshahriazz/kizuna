//! The quick switcher, search, emoji picker, invite form, create channel
//! and confirmations, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Context, Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, Render, SharedString,
    TestAppContext, VisualTestContext, Window,
};
use kizuna_client_core::mock::ChannelKind;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::overlay::DialogEvent;
use kizuna_ui_kit::screen::Place;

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

/// Shift-Tab.
fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn erase(cx: &mut VisualTestContext, n: usize) {
    for _ in 0..n {
        cx.simulate_keystrokes("backspace");
    }
    cx.run_until_parked();
}

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        kizuna_ui_kit::shortcuts::register(cx, shortcuts());
        kizuna_ui_kit::shortcuts::apply(cx);
    });
}

fn open<V: Render + Focusable>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
    setup(cx);
    show(cx, build)
}

/// [`open`], set up already.
fn show<V: Render + Focusable>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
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
fn the_screens_are_overlays() {
    for s in SCREENS {
        assert!(s.id.starts_with("overlays."), "{}", s.id);
        assert_eq!(s.area, "Overlays");
        assert_eq!(s.place, Place::Overlay);
    }
    assert_eq!(SCREENS[0].covers, ["Quick switcher", "Quick switcher › ⌘K"]);
}

#[test]
fn search_finds_every_word_and_marks_them() {
    let found: Vec<u32> = search("rail spacing", &Filters::default())
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(found, [28, 27, 25], "newest first in #design");
    assert_eq!(
        highlights(
            "Rail spacing fixed. Rail!",
            &["rail".into(), "spacing".into()]
        ),
        [0..4, 5..12, 20..24]
    );
    assert!(search("", &Filters::default()).is_empty(), "nothing asked");
    let today = Filters {
        date: DateRange::Today,
        ..Filters::default()
    };
    assert!(search("", &today).iter().all(|m| m.days_ago == 0));
    assert_eq!(mock::around(27).0.map(|m| m.id), Some(26));
    assert_eq!(mock::around(27).1.map(|m| m.id), Some(28));
    assert_eq!(mock::around(1).0, None, "first in its channel");
    assert_eq!(mock::day_label(7), "Nov 26");
}

#[test]
fn skin_tones_follow_the_first_character() {
    assert_eq!(mock::SkinTone::Medium.apply("👍"), "👍🏽");
    assert_eq!(mock::SkinTone::Dark.apply("✌️"), "✌🏿");
    assert_eq!(mock::SkinTone::Default.apply("✌️"), "✌️");
    assert!(mock::EMOJI.len() >= 150);
}

#[test]
fn channel_names_have_rules() {
    assert!(channel_rules("plan-2027").iter().all(|(_, met)| *met));
    assert_eq!(
        channel_error("Plan 2027").as_deref(),
        Some("Use lowercase letters, digits and hyphens only (no spaces).")
    );
    assert_eq!(
        channel_error(&"a".repeat(81)).as_deref(),
        Some("Keep the name to 80 characters or fewer.")
    );
    assert_eq!(
        channel_error("design").as_deref(),
        Some("#design already exists. Choose another name.")
    );
    assert_eq!(channel_error(""), None, "nothing to say yet");
    assert!(!category_rules("SOCIAL")[1].1, "case doesn't matter");
}

#[gpui::test]
fn the_quick_switcher_filters_and_opens(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, QuickSwitcher::new);
    let (seen, _sub) = events::<_, QuickSwitcherEvent>(&view, cx);
    assert!(
        cx.debug_bounds("overlays.quick-switcher:populated")
            .is_some()
    );
    assert_eq!(focused(cx), "field:Go to");
    assert!(view.read_with(cx, |v, _| v.showing_recent()));
    assert_eq!(view.read_with(cx, |v, _| v.shown()), RECENT);

    // ↓ Enter: the second recent one.
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [QuickSwitcherEvent::Open(Target::Dm("dm-mei"))]
    );

    // # looks only through channels.
    type_in(cx, "#dev");
    assert_eq!(
        view.read_with(cx, |v, _| v.shown()),
        [Target::Channel("dev-ops")]
    );
    key(cx, "enter");
    assert_eq!(
        seen.borrow().last(),
        Some(&QuickSwitcherEvent::Open(Target::Channel("dev-ops")))
    );

    // @ only through people; ↑ wraps to the last.
    erase(cx, 4);
    type_in(cx, "@");
    let people = view.read_with(cx, |v, _| v.shown());
    assert!(people.iter().all(|t| matches!(t, Target::Person(_))));
    assert_eq!(people.len(), kizuna_client_core::mock::PEOPLE.len() - 1);
    type_in(cx, "mei");
    assert_eq!(
        view.read_with(cx, |v, _| v.active()),
        Some(Target::Person("mei"))
    );
    key(cx, "enter");
    assert_eq!(
        seen.borrow().last(),
        Some(&QuickSwitcherEvent::Open(Target::Person("mei")))
    );

    // Names find DMs too.
    erase(cx, 4);
    type_in(cx, "mateo");
    let shown = view.read_with(cx, |v, _| v.shown());
    assert!(shown.contains(&Target::Dm("dm-launch")));
    assert!(shown.contains(&Target::Person("mateo")));

    type_in(cx, "zzz");
    assert!(cx.debug_bounds("overlays.quick-switcher:empty").is_some());
}

#[gpui::test]
fn search_filters_and_jumps_in_context(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |w, cx| SearchOverlay::new(None, w, cx));
    let (seen, _sub) = events::<_, SearchEvent>(&view, cx);
    assert!(cx.debug_bounds("overlays.search:populated").is_some());
    assert!(cx.debug_bounds("search-start").is_some(), "recent searches");
    assert_eq!(focused(cx), "field:Search messages");

    type_in(cx, "rail spacing");
    assert_eq!(view.read_with(cx, |v, _| v.results()), [28, 27, 25]);
    assert!(cx.debug_bounds("result-27").is_some());

    // ↓ into the results, ↓, Enter: jump to the second.
    key(cx, "down");
    assert_eq!(focused(cx), "result:28");
    key(cx, "down");
    assert_eq!(focused(cx), "result:27");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [SearchEvent::Jump {
            channel: "design",
            message: 27
        }]
    );

    // Has: File, by keyboard.
    let field = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    erase(cx, 12);
    type_in(cx, "deploy");
    assert!(view.read_with(cx, |v, _| v.results().len()) > 3);
    tab(cx);
    assert_eq!(focused(cx), "button:In: Any channel");
    tab(cx);
    tab(cx);
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "toggle:File");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.filters().has.clone()),
        [Has::File]
    );
    assert_eq!(view.read_with(cx, |v, _| v.results()), [43]);

    // In: the last channel (#random) has none.
    for _ in 0..4 {
        back(cx);
    }
    assert_eq!(focused(cx), "button:In: Any channel");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.filters().channel),
        Some("random")
    );
    assert!(view.read_with(cx, |v, _| v.results().is_empty()));
    assert!(cx.debug_bounds("overlays.search:empty").is_some());

    // Enter in the field jumps to the first result.
    view.update(cx, |v, cx| v.clear_filters(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.focus(&field, cx));
    key(cx, "enter");
    let first = view.read_with(cx, |v, _| v.results()[0]);
    assert_eq!(
        seen.borrow().last(),
        Some(&SearchEvent::Jump {
            channel: mock::message(first).unwrap().channel,
            message: first
        })
    );
}

#[gpui::test]
fn the_emoji_picker_moves_by_rows_and_picks(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, EmojiPicker::new);
    let (seen, _sub) = events::<_, EmojiEvent>(&view, cx);
    assert!(cx.debug_bounds("overlays.emoji:populated").is_some());
    assert_eq!(focused(cx), "field:Search emoji");
    assert_eq!(
        view.read_with(cx, |v, _| v.category()),
        mock::EmojiCategory::Recent
    );
    assert_eq!(view.read_with(cx, |v, _| v.shown()[0].clone()), "👍");

    // The tabs: → shows Smileys.
    tab(cx);
    assert_eq!(focused(cx), "tab:Recent");
    key(cx, "right");
    assert_eq!(focused(cx), "tab:Smileys");
    assert_eq!(
        view.read_with(cx, |v, _| v.category()),
        mock::EmojiCategory::Smileys
    );

    // The grid: ↓ a row, → one, ↑ a row, ↑ again back to the field.
    tab(cx);
    assert_eq!(focused(cx), "emoji:grinning face");
    key(cx, "down");
    assert_eq!(focused(cx), "emoji:slightly smiling face");
    key(cx, "right");
    assert_eq!(focused(cx), "emoji:upside-down face");
    let named = cx.update(|window, cx| view.read(cx).active(window).map(|e| e.name));
    assert_eq!(named, Some("upside-down face"), "named at the bottom");
    key(cx, "up");
    assert_eq!(focused(cx), "emoji:grinning face with big eyes");
    key(cx, "up");
    assert_eq!(focused(cx), "field:Search emoji");
    key(cx, "down");
    assert_eq!(focused(cx), "emoji:grinning face with big eyes");
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [EmojiEvent::Pick("😃".into())]);

    // Skin tone, by keyboard: the last one (dark).
    tab(cx);
    assert_eq!(focused(cx), "button:Skin tone: ✋");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.tone()), mock::SkinTone::Dark);

    // Search; Enter picks the first match, in the tone.
    let field = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    type_in(cx, "thumbs");
    assert_eq!(view.read_with(cx, |v, _| v.shown()), ["👍🏿", "👎🏿"]);
    key(cx, "enter");
    assert_eq!(
        seen.borrow().last(),
        Some(&EmojiEvent::Pick(SharedString::from("👍🏿")))
    );
    let recent: Vec<&str> = cx.update(|_, cx| recent(cx).iter().map(|e| e.glyph).collect());
    assert_eq!(recent[..2], ["👍", "😃"], "picked ones first");

    type_in(cx, "zzz");
    assert!(cx.debug_bounds("overlays.emoji:empty").is_some());
}

#[gpui::test]
fn the_invite_form_copies_and_invites(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, InviteForm::new);
    assert!(cx.debug_bounds("overlays.invite:populated").is_some());
    assert_eq!(focused(cx), "button:Copy link");

    // Copy link: on the clipboard, and the button says so for a while.
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.copied()));
    assert_eq!(focused(cx), "button:Copied");
    let clip = cx
        .update(|_, cx| cx.read_from_clipboard())
        .and_then(|c| c.text());
    assert_eq!(clip.as_deref(), Some(mock::INVITE_LINK));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.copied()));

    // Expires after: the first choice; Max uses: the last.
    tab(cx);
    assert_eq!(focused(cx), "button:Expires after: 7 days");
    press(cx, "enter");
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.expiry()), Expiry::HalfHour);
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: No limit");
    press(cx, "enter");
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.max_uses()), MaxUses::Uses(100));

    // By username: type, Enter adds.
    tab(cx);
    assert_eq!(focused(cx), "field:Invite by username");
    type_in(cx, "zara");
    key(cx, "enter");
    type_in(cx, "@mi");
    key(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.invitees().to_vec()),
        ["zara.ali", "mikko"]
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.summary()),
        "Sends invites to Zara Ali and Mikko Virtanen. Each expires after 30 minutes."
    );

    // A chip removes its person; focus goes back to the field.
    tab(cx);
    assert_eq!(focused(cx), "button:Remove Zara Ali");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.invitees().to_vec()), ["mikko"]);
    assert_eq!(focused(cx), "field:Invite by username");
}

#[gpui::test]
fn create_channel_checks_the_name(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |w, cx| CreateChannel::new(CreateKind::Channel, w, cx));
    let (seen, _sub) = events::<_, CreateEvent>(&view, cx);
    assert!(
        cx.debug_bounds("overlays.create-channel:populated")
            .is_some()
    );
    assert_eq!(focused(cx), "field:Channel name");
    let error =
        |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.error(cx).map(|e| e.to_string()));

    type_in(cx, "design");
    assert_eq!(
        error(cx).as_deref(),
        Some("#design already exists. Choose another name.")
    );
    assert!(!view.read_with(cx, |v, cx| v.valid(cx)));
    erase(cx, 6);
    type_in(cx, "Plan 2027");
    assert_eq!(
        error(cx).as_deref(),
        Some("Use lowercase letters, digits and hyphens only (no spaces).")
    );
    erase(cx, 9);
    type_in(cx, "plan-2027");
    assert_eq!(error(cx), None);
    assert!(view.read_with(cx, |v, cx| v.valid(cx)));
    key(cx, "enter");
    assert_eq!(*seen.borrow(), [CreateEvent::Submit]);

    // Type (arrows choose among what the server offers), category (a menu).
    // Forum, Announcement and private channels are coming soon: shown, never
    // chosen, and arrows and Tab pass over them.
    tab(cx);
    assert_eq!(focused(cx), "radio:Text");
    key(cx, "down");
    assert_eq!(focused(cx), "radio:Text");
    for kind in [ChannelKind::Forum, ChannelKind::Announcement] {
        assert!(!create_channel::type_available(kind));
    }
    view.update(cx, |v, cx| v.set_type(1, cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.channel_type()),
        ChannelKind::Text
    );
    view.update(cx, |v, cx| v.toggle_private(cx));
    assert!(!view.read_with(cx, |v, _| v.private()));
    tab(cx);
    assert_eq!(focused(cx), "button:Category: General");
    press(cx, "enter");
    key(cx, "end");
    press(cx, "enter");
    tab(cx);
    assert_ne!(focused(cx), "switch:Private channel");
    assert_eq!(
        view.read_with(cx, |v, cx| v.result(cx)),
        Some(Created {
            kind: CreateKind::Channel,
            name: "plan-2027".into(),
            channel_type: ChannelKind::Text,
            category: Some("Social"),
            private: false,
        })
    );

    // The Category tab.
    let field = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    back(cx);
    assert_eq!(focused(cx), "tab:Channel");
    key(cx, "right");
    assert_eq!(focused(cx), "tab:Category");
    assert_eq!(view.read_with(cx, |v, _| v.kind()), CreateKind::Category);
    tab(cx);
    assert_eq!(focused(cx), "field:Category name");
    type_in(cx, "social");
    assert_eq!(
        error(cx).as_deref(),
        Some("There is already a social category.")
    );
    assert_eq!(view.read_with(cx, |v, cx| v.result(cx)), None);
    erase(cx, 6);
    type_in(cx, "Projects");
    key(cx, "enter");
    assert_eq!(seen.borrow().len(), 2);
    let made = view.read_with(cx, |v, cx| v.result(cx)).unwrap();
    assert_eq!(
        (made.kind, made.name.as_str()),
        (CreateKind::Category, "Projects")
    );
}

#[gpui::test]
fn confirmations_start_on_cancel(cx: &mut TestAppContext) {
    setup(cx);
    let kind = Confirm::DeleteChannel("design");
    assert_eq!(kind.title(), "Delete #design?");
    assert!(kind.destructive());
    assert!(!Confirm::SignOut.destructive());
    assert!(!Confirm::LeaveChannel("general").destructive());
    assert!(Confirm::LeaveChannel("security").destructive(), "private");
    let ids = [
        Confirm::LeaveChannel("general"),
        Confirm::LeaveWorkspace("kizuna"),
        Confirm::SignOut,
        Confirm::DeleteChannel("design"),
        Confirm::RevokeInvite,
    ]
    .map(Confirm::action_id);
    assert!(ids.iter().all(|id| *id != CANCEL));
    assert_eq!(Confirm::LeaveWorkspace("kizuna").title(), "Leave Kizuna?");

    let (dialog, cx) = cx.add_window_view(move |w, cx| confirm_dialog(kind, w, cx));
    let (seen, _sub) = events::<_, DialogEvent>(&dialog, cx);
    dialog.update_in(cx, |d, w, cx| d.focus_initial(w, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("overlays.confirm:populated").is_some());
    assert!(cx.debug_bounds("confirm-subject").is_some());
    assert_eq!(focused(cx), "button:Cancel");
    press(cx, "enter");
    tab(cx);
    assert_eq!(focused(cx), "button:Delete channel");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [
            DialogEvent::Action(CANCEL.into()),
            DialogEvent::Action(kind.action_id().into())
        ]
    );
}

/// A session standing in for a signed-in server, where the person made
/// "Garden" of `kind`.
fn on_a_server(
    cx: &mut TestAppContext,
    kind: kizuna_session::WorkspaceKind,
) -> (Entity<kizuna_session::Session>, kizuna_session::Workspace) {
    setup(cx);
    let session = cx.update(|cx| {
        kizuna_session::init_as_server(Box::new(kizuna_session::MockBackend::connected()), cx)
    });
    session.update(cx, |s, cx| {
        s.create_workspace("Garden", kind, cx);
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let garden = session.read_with(cx, |s, _| s.workspaces().list()[0].clone());
    (session, garden)
}

fn heard(session: &Entity<kizuna_session::Session>, cx: &mut VisualTestContext) -> String {
    session.read_with(cx, |s, _| {
        s.announcement()
            .map(|a| a.text.to_string())
            .unwrap_or_default()
    })
}

/// A real workspace: a team's defaults; "Create link" asks the server,
/// the link shows and copies; other choices make a new one.
#[gpui::test]
fn a_real_workspace_s_link_comes_from_the_server(cx: &mut TestAppContext) {
    let (session, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Team);
    let (view, cx) = show(cx, move |w, cx| InviteForm::for_workspace(&garden, w, cx));
    assert!(cx.debug_bounds("overlays.invite:populated").is_some());
    assert!(view.read_with(cx, |v, _| v.is_live()));
    assert_eq!(
        view.read_with(cx, |v, _| v.link_choices()),
        Some((604_800, 25))
    );
    assert!(view.read_with(cx, |v, _| v.link().is_none()));
    assert_eq!(focused(cx), "button:Create link");

    // No made-up people: inviting by username is coming soon.
    let first = mock::CANDIDATES[0].username;
    let selector: &'static str = Box::leak(format!("candidate-{first}").into_boxed_str());
    assert!(cx.debug_bounds(selector).is_none());
    assert!(view.read_with(cx, |v, _| v.active().is_none()));

    // The selects say the contract's labels.
    tab(cx);
    assert_eq!(focused(cx), "button:Expires after: 7 days");
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: 25 uses");
    // The username field is unavailable: Tab passes over it.
    tab(cx);
    assert_ne!(focused(cx), "field:Invite by username");
    back(cx);
    back(cx);
    back(cx);
    assert_eq!(focused(cx), "button:Create link");

    // Create: busy, then the server's link.
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.creating()));
    assert_eq!(heard(&session, cx), "Creating the invite link…");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.creating()));
    let link = view
        .read_with(cx, |v, _| v.link().map(str::to_owned))
        .expect("a link");
    assert!(link.starts_with("http://127.0.0.1:9/invite/"), "{link}");
    assert_eq!(
        heard(&session, cx),
        "Invite link ready. It expires after 7 days or 25 uses, whichever comes first."
    );
    assert_eq!(focused(cx), "button:Copy link");

    // Copy: on the clipboard, and read out.
    press(cx, "enter");
    let clip = cx
        .update(|_, cx| cx.read_from_clipboard())
        .and_then(|c| c.text());
    assert_eq!(clip.as_deref(), Some(link.as_str()));
    assert_eq!(heard(&session, cx), "Invite link copied.");
    assert_eq!(focused(cx), "button:Copied");
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();

    // Other choices: a new link to create; then a different one.
    tab(cx);
    press(cx, "enter");
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.link_choices()),
        Some((1_800, 25))
    );
    assert!(view.read_with(cx, |v, _| v.link().is_none()));
    back(cx);
    assert_eq!(focused(cx), "button:Create new link");
    press(cx, "enter");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let again = view
        .read_with(cx, |v, _| v.link().map(str::to_owned))
        .expect("a new link");
    assert_ne!(again, link);
    // Choices not offered are not taken.
    view.update(cx, |v, cx| v.set_link_choices(42, 25, cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.link_choices()),
        Some((1_800, 25))
    );
}

/// A community starts with no use limit.
#[gpui::test]
fn a_community_s_link_starts_without_a_limit(cx: &mut TestAppContext) {
    let (_, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Community);
    let (view, cx) = show(cx, move |w, cx| InviteForm::for_workspace(&garden, w, cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.link_choices()),
        Some((604_800, 0))
    );
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: No limit");
}

/// The server's refusal shows under the form and is read out at once.
#[gpui::test]
fn a_refused_link_says_why(cx: &mut TestAppContext) {
    let (session, mut elsewhere) = on_a_server(cx, kizuna_session::WorkspaceKind::Team);
    // Someone else's workspace: this person may not invite to it.
    elsewhere.id = "0192e0a0-0000-7000-8000-0000000000ff".into();
    let (view, cx) = show(cx, move |w, cx| {
        InviteForm::for_workspace(&elsewhere, w, cx)
    });
    press(cx, "enter");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let why = view
        .read_with(cx, |v, _| v.error().map(ToString::to_string))
        .expect("an error");
    assert!(why.contains("invites"), "{why}");
    assert!(view.read_with(cx, |v, _| v.link().is_none()));
    assert!(session.read_with(cx, |s, _| s.announcement().is_some_and(|a| a.urgent)));
    assert_eq!(heard(&session, cx), why);
    assert_eq!(focused(cx), "button:Create link");
}
