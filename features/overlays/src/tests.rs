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
    let kind = Confirm::ArchiveChannel("design");
    assert_eq!(kind.title(), "Archive #design?");
    assert!(
        kind.consequence().contains("are kept"),
        "archived, not deleted"
    );
    assert!(kind.destructive());
    assert!(!Confirm::SignOut.destructive());
    assert!(!Confirm::LeaveChannel("general").destructive());
    assert!(Confirm::LeaveChannel("security").destructive(), "private");
    let ids = [
        Confirm::LeaveChannel("general"),
        Confirm::LeaveWorkspace("kizuna"),
        Confirm::SignOut,
        Confirm::ArchiveChannel("design"),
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
    assert_eq!(focused(cx), "button:Archive channel");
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

/// Lets the session's mock server answer.
fn answer(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

/// A session standing in for a signed-in server where the person is a
/// member (the base role, not an Admin) of someone else's "Allotment" of
/// `kind`, joined by invite.
fn a_member_of(
    cx: &mut TestAppContext,
    kind: kizuna_session::WorkspaceKind,
) -> (Entity<kizuna_session::Session>, kizuna_session::Workspace) {
    setup(cx);
    let theirs = kizuna_session::Workspace {
        id: "0192e0a0-0000-7000-8000-0000000000aa".into(),
        slug: "allotment".into(),
        name: "Allotment".into(),
        kind,
        owner_id: "0192e0a0-0000-7000-8000-0000000000bb".into(),
        default_channel: None,
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: kizuna_session::WorkspaceVisibility::default(),
    };
    let mut backend = kizuna_session::MockBackend::connected();
    backend.add_invite_to(
        theirs.clone(),
        kizuna_session::Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: theirs.id.clone(),
            created_by: theirs.owner_id.clone(),
            created_by_name: "Grace".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 1,
            revoked: false,
        },
    );
    let session = cx.update(|cx| kizuna_session::init_as_server(Box::new(backend), cx));
    session.update(cx, |s, cx| {
        s.accept_invite("8XK2PQ7M4D9R", cx);
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let joined = session.read_with(cx, |s, _| {
        s.workspaces()
            .get(&theirs.id)
            .cloned()
            .expect("joined the workspace")
    });
    (session, joined)
}

/// The names of `workspace`'s channels, as the session has them.
fn channel_names(
    session: &Entity<kizuna_session::Session>,
    workspace: &str,
    cx: &mut VisualTestContext,
) -> Vec<String> {
    session.read_with(cx, |s, _| {
        s.channels()
            .get(workspace)
            .map(|l| l.channels.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default()
    })
}

/// A team member (not an Admin) creates a channel: the name is checked
/// against the workspace's real channels before sending; Create says
/// "Creating…", then the server's channel arrives and the form is done.
#[gpui::test]
fn a_team_member_creates_a_channel_on_the_server(cx: &mut TestAppContext) {
    let (session, team) = a_member_of(cx, kizuna_session::WorkspaceKind::Team);
    let id = team.id.clone();
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&team, CreateKind::Channel, None, w, cx)
    });
    let (seen, _sub) = events::<_, CreateEvent>(&view, cx);
    answer(cx);
    assert!(view.read_with(cx, |v, _| v.is_live()));
    assert!(view.read_with(cx, |v, cx| v.denied(cx).is_none()));
    assert!(
        cx.debug_bounds("overlays.create-channel:populated")
            .is_some()
    );
    assert_eq!(focused(cx), "field:Channel name");
    assert_eq!(channel_names(&session, &id, cx), ["general", "random"]);
    let error =
        |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.error(cx).map(|e| e.to_string()));

    // Taken: refused here, nothing sent.
    type_in(cx, "random");
    assert_eq!(
        error(cx).as_deref(),
        Some("#random already exists. Choose another name.")
    );
    assert!(!view.read_with(cx, |v, cx| v.can_create(cx)));
    let action = view.read_with(cx, |v, cx| v.create_action(cx));
    assert!(action.disabled && !action.available(), "Create unavailable");
    key(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.creating()));
    erase(cx, 6);
    type_in(cx, "Plan 2027");
    assert_eq!(
        error(cx).as_deref(),
        Some("Use lowercase letters, digits and hyphens only (no spaces).")
    );
    erase(cx, 9);
    type_in(cx, "plan-2027");
    assert_eq!(error(cx), None);
    assert!(view.read_with(cx, |v, cx| v.can_create(cx)));

    // Text only: Forum and Announcement are coming soon, as the contract says.
    tab(cx);
    assert_eq!(focused(cx), "radio:Text");
    for kind in [ChannelKind::Forum, ChannelKind::Announcement] {
        assert!(!create_channel::offered(kind));
    }
    assert!(create_channel::offered(ChannelKind::Text));
    // No categories in a team: "No category".
    tab(cx);
    assert_eq!(focused(cx), "button:Category: No category");
    // A topic; the Private switch (coming soon) is passed over.
    tab(cx);
    assert_eq!(focused(cx), "field:Topic");
    type_in(cx, "Next year");
    tab(cx);
    assert_ne!(focused(cx), "switch:Private channel");

    // The dialog's Create: ready, and it keeps the dialog open.
    let action = view.read_with(cx, |v, cx| v.create_action(cx));
    assert_eq!(
        (action.id.as_ref(), action.label.as_ref()),
        (CREATE, "Create")
    );
    assert!(action.available() && action.keeps_open);

    // Pressed: busy (no second create), then made.
    view.update(cx, |v, cx| v.create(cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.creating()));
    assert_eq!(heard(&session, cx), "Creating #plan-2027…");
    let action = view.read_with(cx, |v, cx| v.create_action(cx));
    assert_eq!(action.label.as_ref(), "Creating…");
    assert!(action.loading && !action.disabled && !action.available());
    view.update(cx, |v, cx| v.create(cx));
    answer(cx);
    assert!(!view.read_with(cx, |v, _| v.creating()));
    assert_eq!(*seen.borrow(), [CreateEvent::Done]);
    assert_eq!(heard(&session, cx), "Created #plan-2027.");
    assert_eq!(
        channel_names(&session, &id, cx),
        ["general", "random", "plan-2027"],
        "made once"
    );
    let topic = session.read_with(cx, |s, _| {
        s.channels()
            .get(&id)
            .and_then(|l| l.channel_named("plan-2027"))
            .map(|c| c.topic.clone())
    });
    assert_eq!(topic.as_deref(), Some("Next year"));
}

/// In someone else's community the person may create neither: each tab
/// says why instead of a form; Create can't go.
#[gpui::test]
fn a_community_member_is_told_why_not(cx: &mut TestAppContext) {
    let (_, community) = a_member_of(cx, kizuna_session::WorkspaceKind::Community);
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&community, CreateKind::Channel, None, w, cx)
    });
    answer(cx);
    assert_eq!(
        view.read_with(cx, |v, cx| v.denied(cx)),
        Some(kizuna_session::channels::NO_CHANNELS)
    );
    assert_eq!(
        kizuna_session::channels::NO_CHANNELS,
        "You can't create channels in this workspace."
    );
    // The name field went once the server said: focus is on the tab.
    assert_eq!(focused(cx), "tab:Channel");
    assert!(!view.read_with(cx, |v, cx| v.can_create(cx)));
    key(cx, "right");
    assert_eq!(focused(cx), "tab:Category");
    assert_eq!(
        view.read_with(cx, |v, cx| v.denied(cx)),
        Some("Only admins can create categories in this workspace.")
    );
    view.update(cx, |v, cx| v.create(cx));
    assert!(!view.read_with(cx, |v, _| v.creating()));
    assert!(view.read_with(cx, |v, cx| v.create_action(cx).disabled));
}

/// An Admin makes a category (its name checked against the real ones); a
/// team member sees why they can't.
#[gpui::test]
fn admins_create_categories(cx: &mut TestAppContext) {
    let (session, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Community);
    let id = garden.id.clone();
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&garden, CreateKind::Category, None, w, cx)
    });
    let (seen, _sub) = events::<_, CreateEvent>(&view, cx);
    answer(cx);
    assert_eq!(view.read_with(cx, |v, cx| v.denied(cx)), None);
    assert_eq!(focused(cx), "field:Category name");
    type_in(cx, "information");
    assert_eq!(
        view.read_with(cx, |v, cx| v.error(cx).map(|e| e.to_string())),
        Some("There is already a Information category.".to_owned())
    );
    erase(cx, 11);
    type_in(cx, "Projects");
    key(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.creating()));
    answer(cx);
    assert_eq!(*seen.borrow(), [CreateEvent::Done]);
    assert_eq!(heard(&session, cx), "Created the Projects category.");
    let categories: Vec<String> = session.read_with(cx, |s, _| {
        s.channels()
            .get(&id)
            .map(|l| l.categories.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default()
    });
    assert_eq!(categories, ["Information", "Text channels", "Projects"]);
}

#[gpui::test]
fn a_team_member_may_not_create_categories(cx: &mut TestAppContext) {
    let (_, team) = a_member_of(cx, kizuna_session::WorkspaceKind::Team);
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&team, CreateKind::Category, None, w, cx)
    });
    answer(cx);
    assert_eq!(
        view.read_with(cx, |v, cx| v.denied(cx)),
        Some(kizuna_session::channels::NO_CATEGORIES)
    );
    assert_eq!(focused(cx), "tab:Category");
    // Channels are theirs to create in a team.
    key(cx, "left");
    assert_eq!(view.read_with(cx, |v, cx| v.denied(cx)), None);
}

/// A category's "+": that category is chosen, and the channel goes in it.
#[gpui::test]
fn a_category_s_plus_chooses_it(cx: &mut TestAppContext) {
    let (session, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Community);
    let id = garden.id.clone();
    session.update(cx, |s, cx| s.fetch_channels(id.clone(), cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let text_channels = session
        .read_with(cx, |s, _| {
            s.channels()
                .get(&id)?
                .categories
                .iter()
                .find(|c| c.name == "Text channels")
                .map(|c| c.id.clone())
        })
        .expect("the template's category");
    let chosen = text_channels.clone();
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&garden, CreateKind::Channel, Some(chosen), w, cx)
    });
    assert_eq!(
        view.read_with(cx, |v, _| v.category_id().map(str::to_owned)),
        Some(text_channels.clone())
    );
    type_in(cx, "plans");
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Category: Text channels");
    // The menu lists the real categories; "No category" first.
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "escape");
    let field = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    key(cx, "enter");
    answer(cx);
    let category = session.read_with(cx, |s, _| {
        s.channels()
            .get(&id)
            .and_then(|l| l.channel_named("plans"))
            .and_then(|c| c.category_id.clone())
    });
    assert_eq!(category, Some(text_channels));
    // A category the workspace doesn't have isn't kept.
    view.update(cx, |v, cx| v.set_category_id(Some("nope"), cx));
    assert!(view.read_with(cx, |v, _| v.category_id().is_none()));
}

/// The server refuses (someone took the name first): it shows under the
/// form, is read out at once, and the dialog stays.
#[gpui::test]
fn a_refused_channel_says_why(cx: &mut TestAppContext) {
    let (session, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Team);
    let id = garden.id.clone();
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&garden, CreateKind::Channel, None, w, cx)
    });
    let (seen, _sub) = events::<_, CreateEvent>(&view, cx);
    answer(cx);
    type_in(cx, "plans");
    // Someone else's create gets there first.
    session.update(cx, |s, cx| {
        s.create_channel(id.clone(), "plans", None, "", cx);
    });
    key(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.creating()));
    answer(cx);
    let why = view
        .read_with(cx, |v, _| v.server_error().map(ToString::to_string))
        .expect("the server's words");
    assert_eq!(why, "#plans already exists. Choose another name.");
    assert!(session.read_with(cx, |s, _| s.announcement().is_some_and(|a| a.urgent)));
    assert_eq!(heard(&session, cx), why);
    assert!(seen.borrow().is_empty(), "still open");
    assert!(!view.read_with(cx, |v, _| v.creating()));
}

/// Offline: the create waits, and the form says so.
#[gpui::test]
fn an_offline_create_waits(cx: &mut TestAppContext) {
    let (session, garden) = on_a_server(cx, kizuna_session::WorkspaceKind::Team);
    let (view, cx) = show(cx, move |w, cx| {
        CreateChannel::for_workspace(&garden, CreateKind::Channel, None, w, cx)
    });
    let (seen, _sub) = events::<_, CreateEvent>(&view, cx);
    answer(cx);
    session.update(cx, |s, cx| {
        s.simulate(
            kizuna_session::Simulation::Network(kizuna_session::Network::Offline),
            cx,
        );
    });
    cx.run_until_parked();
    type_in(cx, "later");
    key(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.creating()));
    assert_eq!(
        heard(&session, cx),
        "You're offline. It's created when you're back online."
    );
    session.update(cx, |s, cx| {
        s.simulate(
            kizuna_session::Simulation::Network(kizuna_session::Network::Normal),
            cx,
        );
    });
    for _ in 0..30 {
        answer(cx);
    }
    assert_eq!(*seen.borrow(), [CreateEvent::Done]);
}
