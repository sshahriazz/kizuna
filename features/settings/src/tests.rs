//! The settings page and each of its pages, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext,
};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::screen::Place;
use kizuna_ui_kit::{ActiveTheme, Variant, a11y, shortcuts, theme};

use super::*;
use crate::accessibility::AccessibilitySettings;
use crate::keybindings::KeybindingSettings;
use crate::notifications::NotificationSettings;
use crate::privacy::{Export, PrivacySettings};
use crate::profile::ProfileSettings;
use crate::security::SecuritySettings;
use crate::sessions::SessionSettings;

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

/// Tab (the shell's root moves focus; the page stands alone here).
fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

/// Tabs until `name` has focus (at most 30 times).
fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..30 {
        if focused(cx) == name {
            return;
        }
        tab(cx);
    }
    panic!("never reached {name}; focus is on {}", focused(cx));
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn open(cx: &mut TestAppContext) -> (Entity<SettingsPage>, &mut VisualTestContext) {
    cx.update(kizuna_ui_kit::init);
    let (view, cx) = cx.add_window_view(SettingsPage::new);
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

/// Opens the page at `id` and moves focus into it (Enter on its nav item).
fn open_at<'a>(
    cx: &'a mut TestAppContext,
    id: &str,
) -> (Entity<SettingsPage>, &'a mut VisualTestContext) {
    let (page, cx) = open(cx);
    assert!(page.update_in(cx, |p, w, cx| p.select(id, w, cx)));
    cx.run_until_parked();
    press(cx, "enter");
    (page, cx)
}

fn sub<T: 'static>(page: &Entity<SettingsPage>, id: &str, cx: &mut VisualTestContext) -> Entity<T> {
    page.read_with(cx, |p, _| p.page_as::<T>(id)).expect("page")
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
fn the_screens_are_pages_of_this_area() {
    let mut ids: Vec<&str> = SCREENS.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), SCREENS.len());
    for s in SCREENS {
        assert!(s.id.starts_with("settings."));
        assert_eq!(s.area, "Settings: user");
        assert_eq!(s.place, Place::Page);
        assert!(s.path.starts_with("⌘, → "));
        assert_eq!(s.covers[0], s.name, "each page covers its own item");
    }
}

#[gpui::test]
fn select_shows_every_page(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.profile");
    assert!(cx.debug_bounds("settings-page").is_some());
    for s in SCREENS {
        assert!(page.update_in(cx, |p, w, cx| p.select(s.id, w, cx)));
        cx.run_until_parked();
        assert_eq!(page.read_with(cx, |p, _| p.current()), s.id);
        let selector: &'static str = Box::leak(format!("{}:populated", s.id).into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some(), "{} shown", s.id);
        assert_eq!(focused(cx), format!("option:{}", s.name), "the nav follows");
    }
    assert!(!page.update_in(cx, |p, w, cx| p.select("settings.nope", w, cx)));
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.security");
}

#[gpui::test]
fn the_navigation_moves_by_arrows_and_esc_closes(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let (seen, _sub) = events::<_, SettingsEvent>(&page, cx);
    assert_eq!(focused(cx), "option:Profile");
    key(cx, "down");
    assert_eq!(focused(cx), "option:Sessions and devices");
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.sessions");
    assert!(cx.debug_bounds("settings.sessions:populated").is_some());
    key(cx, "end");
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.security");
    key(cx, "home");
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.profile");

    // Enter goes into the page; Shift-Tab back out.
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Change picture");
    back(cx);
    assert_eq!(focused(cx), "option:Profile");
    back(cx);
    assert_eq!(focused(cx), "button:Close settings");
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [SettingsEvent::Close]);

    // Esc, from anywhere a control doesn't use it.
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Change picture");
    key(cx, "escape");
    assert_eq!(*seen.borrow(), [SettingsEvent::Close, SettingsEvent::Close]);
}

#[gpui::test]
fn the_profile_edits_and_saves(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.profile");
    let profile = sub::<ProfileSettings>(&page, "settings.profile", cx);
    assert!(cx.debug_bounds("settings.profile:populated").is_some());
    assert_eq!(
        profile.read_with(cx, |v, cx| v.display_name(cx)),
        "Ada Okafor"
    );
    assert_eq!(profile.read_with(cx, |v, _| v.time_zone()), "Lagos (UTC+1)");

    let before = profile.read_with(cx, |v, _| v.picture());
    press(cx, "enter");
    assert_ne!(profile.read_with(cx, |v, _| v.picture()), before, "cycles");

    tab(cx);
    assert_eq!(focused(cx), "field:Display name");
    key(cx, "secondary-a backspace");
    press(cx, "enter");
    assert!(!profile.read_with(cx, |v, _| v.saved()), "a name is needed");
    type_in(cx, "Ada O.");
    key(cx, "enter");
    assert!(profile.read_with(cx, |v, _| v.saved()));
    assert!(cx.debug_bounds("profile-saved").is_some());
    assert_eq!(profile.read_with(cx, |v, cx| v.display_name(cx)), "Ada O.");

    tab(cx);
    assert_eq!(focused(cx), "field:Pronouns");
    tab(cx);
    assert_eq!(focused(cx), "field:Title");
    tab(cx);
    assert_eq!(focused(cx), "button:Time zone: Lagos (UTC+1)");
    press(cx, "enter");
    assert!(profile.read_with(cx, |v, _| v.menu_open()));
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(
        profile.read_with(cx, |v, _| v.time_zone()),
        "Honolulu (UTC−10)"
    );
    assert!(!profile.read_with(cx, |v, _| v.saved()), "changed since");
    assert_eq!(focused(cx), "button:Time zone: Honolulu (UTC−10)");
    tab(cx);
    assert_eq!(focused(cx), "button:Save");
    press(cx, "enter");
    assert!(profile.read_with(cx, |v, _| v.saved()));
}

#[gpui::test]
fn sessions_are_revoked_after_a_question(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.sessions");
    let sessions = sub::<SessionSettings>(&page, "settings.sessions", cx);
    assert!(cx.debug_bounds("settings.sessions:populated").is_some());
    assert_eq!(focused(cx), "session:MacBook Pro");
    assert!(sessions.read_with(cx, |v, _| v.sessions()[0].this_device));

    // Enter on this device does nothing; on another, asks.
    press(cx, "enter");
    assert!(!sessions.read_with(cx, |v, _| v.dialog_open()));
    key(cx, "down");
    assert_eq!(focused(cx), "session:iPhone 15");
    press(cx, "enter");
    assert!(sessions.read_with(cx, |v, _| v.dialog_open()));
    assert_eq!(focused(cx), "button:Cancel", "the safe choice");
    press(cx, "enter");
    assert_eq!(sessions.read_with(cx, |v, _| v.sessions().len()), 5, "kept");
    assert_eq!(focused(cx), "session:iPhone 15");

    // The row's own Revoke button.
    tab(cx);
    assert_eq!(focused(cx), "button:Revoke");
    press(cx, "enter");
    tab(cx);
    assert_eq!(focused(cx), "button:Revoke session");
    press(cx, "enter");
    let devices = |cx: &mut VisualTestContext| {
        sessions.read_with(cx, |v, _| {
            v.sessions().iter().map(|s| s.device).collect::<Vec<_>>()
        })
    };
    assert_eq!(
        devices(cx),
        [
            "MacBook Pro",
            "Framework Laptop",
            "Windows desktop",
            "Pixel 8"
        ]
    );
    assert!(cx.debug_bounds("sessions-notice").is_some());
    assert_eq!(focused(cx), "session:Framework Laptop", "back to the list");

    // Everywhere else.
    tab_to(cx, "button:Sign out of all other sessions");
    press(cx, "enter");
    tab(cx);
    assert_eq!(focused(cx), "button:Sign out other sessions");
    press(cx, "enter");
    assert_eq!(devices(cx), ["MacBook Pro"]);
}

#[gpui::test]
fn notifications_switch_choose_and_ask_the_shell(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.notifications");
    let view = sub::<NotificationSettings>(&page, "settings.notifications", cx);
    let (seen, _sub) = events::<_, SettingsEvent>(&page, cx);
    assert!(
        cx.debug_bounds("settings.notifications:populated")
            .is_some()
    );

    assert_eq!(focused(cx), "switch:Desktop notifications");
    press(cx, "space");
    assert!(!view.read_with(cx, |v, _| v.desktop()));
    tab(cx);
    assert_eq!(focused(cx), "switch:Sounds");
    press(cx, "space");
    assert!(!view.read_with(cx, |v, _| v.sounds()));
    tab(cx);
    assert_eq!(focused(cx), "button:Do not disturb schedule…");
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [SettingsEvent::OpenDndSchedule]);

    tab(cx);
    assert_eq!(focused(cx), "option:Mentions and direct messages");
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.level()), "Nothing");
    key(cx, "up");
    key(cx, "up");
    assert_eq!(view.read_with(cx, |v, _| v.level()), "All new messages");

    // The first channel's own setting.
    tab(cx);
    let (channel, before) = view.read_with(cx, |v, _| v.overrides()[0]);
    assert_eq!(focused(cx), format!("button:#{channel}: {before}"));
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.overrides()[0]),
        (channel, "Nothing")
    );

    tab_to(cx, "button:Email digest: Weekly");
    press(cx, "enter");
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.digest()), "Never");

    tab_to(cx, "button:Preview a notification");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [
            SettingsEvent::OpenDndSchedule,
            SettingsEvent::PreviewNotification
        ]
    );
}

#[gpui::test]
fn appearance_applies_theme_density_and_text_size(cx: &mut TestAppContext) {
    let (_, cx) = open_at(cx, "settings.appearance");
    assert!(cx.debug_bounds("settings.appearance:populated").is_some());
    assert_eq!(focused(cx), "option:Match system");
    key(cx, "down");
    assert_eq!(
        cx.update(|_, cx| theme::preference(cx)),
        ThemePreference::Light
    );
    key(cx, "down");
    assert_eq!(cx.update(|_, cx| cx.theme().variant), Variant::Dark);
    key(cx, "down");
    assert_eq!(cx.update(|_, cx| cx.theme().variant), Variant::HighContrast);

    tab(cx);
    assert_eq!(focused(cx), "option:Comfortable");
    key(cx, "down");
    assert_eq!(cx.update(|_, cx| choices(cx).density), Density::Compact);

    let percent = |cx: &mut VisualTestContext| cx.update(|_, cx| appearance::text_percent(cx));
    tab(cx);
    assert_eq!(focused(cx), "button:Smaller text");
    press(cx, "enter");
    assert_eq!(percent(cx), 90);
    press(cx, "enter");
    assert_eq!(percent(cx), 90, "stays at the smallest");
    tab(cx);
    assert_eq!(focused(cx), "button:Bigger text");
    for _ in 0..3 {
        press(cx, "enter");
    }
    assert_eq!(percent(cx), 120);
    assert_eq!(cx.update(|_, cx| a11y::rem_size(cx)), 16.0 * 1.2);
    tab(cx);
    assert_eq!(focused(cx), "button:Reset");
    press(cx, "enter");
    assert_eq!(percent(cx), 100);
    assert_eq!(cx.update(|_, cx| a11y::prefs(cx).text_scale_override), None);
}

use kizuna_ui_kit::ThemePreference;

#[gpui::test]
fn accessibility_switches_apply(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.accessibility");
    let _ = sub::<AccessibilitySettings>(&page, "settings.accessibility", cx);
    assert!(
        cx.debug_bounds("settings.accessibility:populated")
            .is_some()
    );
    assert_eq!(focused(cx), "switch:Reduce motion");
    press(cx, "space");
    assert!(cx.update(|_, cx| choices(cx).reduce_motion && cx.reduce_motion()));
    tab(cx);
    assert_eq!(focused(cx), "switch:Always show focus rings");
    press(cx, "space");
    tab(cx);
    assert_eq!(focused(cx), "switch:Underline links");
    press(cx, "space");
    tab(cx);
    assert_eq!(focused(cx), "switch:Increase contrast");
    press(cx, "space");
    assert_eq!(
        cx.update(|_, cx| cx.theme().variant),
        Variant::HighContrast,
        "matching the system, contrast goes up"
    );
    tab(cx);
    assert_eq!(focused(cx), "switch:Announce new messages");
    press(cx, "space");
    let c = cx.update(|_, cx| choices(cx));
    assert!(c.focus_rings && c.underline_links && c.increase_contrast);
    assert!(!c.announce_messages);

    // Off again.
    back(cx);
    press(cx, "space");
    assert_ne!(cx.update(|_, cx| cx.theme().variant), Variant::HighContrast);
}

#[gpui::test]
fn keybindings_search_rebind_and_reset(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.keybindings");
    let view = sub::<KeybindingSettings>(&page, "settings.keybindings", cx);
    let (seen, _sub) = events::<_, SettingsEvent>(&page, cx);
    assert!(cx.debug_bounds("settings.keybindings:populated").is_some());
    let all = view.read_with(cx, |v, _| v.shown().len());
    assert!(all >= 20, "every registered shortcut: {all}");
    assert_eq!(focused(cx), "field:Find a shortcut");

    type_in(cx, "bigger");
    let shown: Vec<&str> = view.read_with(cx, |v, _| v.shown().iter().map(|b| b.id).collect());
    assert_eq!(shown, ["kit.text-bigger"]);

    // Change: the next keys are the shortcut.
    tab(cx);
    assert_eq!(focused(cx), "button:Change");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.recording()),
        Some("kit.text-bigger")
    );
    // A plain letter would get in the way of typing: refused, still waiting.
    key(cx, "k");
    assert!(view.read_with(cx, |v, _| v.error().is_some()));
    assert_eq!(
        view.read_with(cx, |v, _| v.recording()),
        Some("kit.text-bigger")
    );
    key(cx, "secondary-shift-b");
    assert_eq!(view.read_with(cx, |v, _| v.recording()), None);
    assert_eq!(
        cx.update(|_, cx| shortcuts::display(cx, "kit.text-bigger"))
            .as_deref(),
        Some(if cfg!(target_os = "macos") {
            "⇧⌘B"
        } else {
            "Ctrl+Shift+B"
        })
    );
    assert!(view.read_with(cx, |v, _| v.shown()[0].changed));
    // It works at once.
    key(cx, "secondary-shift-b");
    assert_eq!(cx.update(|_, cx| appearance::text_percent(cx)), 110);

    // Reset.
    tab(cx);
    assert_eq!(focused(cx), "button:Reset");
    press(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.shown()[0].changed));
    assert_eq!(
        cx.update(|_, cx| shortcuts::display(cx, "kit.text-bigger"))
            .as_deref(),
        Some(if cfg!(target_os = "macos") {
            "⌘="
        } else {
            "Ctrl+="
        })
    );

    // Enter on a row records too; Esc cancels (and doesn't close settings).
    tab_to(cx, "shortcut:Bigger text");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.recording()),
        Some("kit.text-bigger")
    );
    key(cx, "escape");
    assert_eq!(view.read_with(cx, |v, _| v.recording()), None);
    assert!(seen.borrow().is_empty(), "Esc went to the recording");
    assert!(!view.read_with(cx, |v, _| v.shown()[0].changed));

    // An empty search lists everything again.
    back(cx);
    back(cx);
    assert_eq!(focused(cx), "field:Find a shortcut");
    key(cx, "secondary-a backspace");
    assert_eq!(view.read_with(cx, |v, _| v.shown().len()), all);

    // Recording stops when focus goes elsewhere (a click on the navigation).
    tab_to(cx, "button:Change");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.recording().is_some()));
    let nav = page.read_with(cx, |p, cx| p.focus_handle(cx));
    cx.update(|window, cx| window.focus(&nav, cx));
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.recording()), None);
    assert_eq!(page.read_with(cx, |p, _| p.current()), "settings.privacy");
}

#[gpui::test]
fn privacy_exports_consents_and_deletes(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.privacy");
    let view = sub::<PrivacySettings>(&page, "settings.privacy", cx);
    assert!(cx.debug_bounds("settings.privacy:populated").is_some());

    assert_eq!(focused(cx), "button:Export my data");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.export()), Export::Preparing);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.export()), Export::Ready);
    assert!(cx.debug_bounds("export-link").is_some());
    tab(cx);
    assert_eq!(focused(cx), "link:export");

    tab(cx);
    assert_eq!(focused(cx), "switch:Product analytics");
    press(cx, "space");
    assert_eq!(
        view.read_with(cx, |v, _| v.consents()[0]),
        ("analytics", false)
    );
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "switch:Product announcements by email");
    press(cx, "space");
    assert_eq!(
        view.read_with(cx, |v, _| v.consents()[2]),
        ("announcements", true)
    );

    // Delete: the words first.
    tab_to(cx, "button:Delete my account…");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.dialog_open()));
    assert_eq!(focused(cx), "field:Type delete my account");
    type_in(cx, "delete my");
    key(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.scheduled()), "not yet");
    tab(cx);
    assert_eq!(
        focused(cx),
        "button:Cancel",
        "Delete is off until the words match"
    );
    back(cx);
    type_in(cx, " account");
    let confirm = view
        .read_with(cx, |v, _| v.confirmation().cloned())
        .expect("open");
    assert!(confirm.read_with(cx, |c, cx| c.matches(cx)));
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Delete my account");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.scheduled()));
    assert!(!view.read_with(cx, |v, _| v.dialog_open()));
    assert!(cx.debug_bounds("deletion-scheduled").is_some());
    assert_eq!(focused(cx), "button:Undo");
    press(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.scheduled()));
    assert_eq!(focused(cx), "button:Delete my account…");
}

#[gpui::test]
fn security_activity_filters_and_advises(cx: &mut TestAppContext) {
    let (page, cx) = open_at(cx, "settings.security");
    let view = sub::<SecuritySettings>(&page, "settings.security", cx);
    assert!(cx.debug_bounds("settings.security:populated").is_some());
    assert_eq!(view.read_with(cx, |v, _| v.shown().len()), 8);

    assert_eq!(focused(cx), "button:Show: All activity");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "down");
    key(cx, "down");
    key(cx, "down");
    key(cx, "down");
    press(cx, "enter");
    let kinds: Vec<_> = view.read_with(cx, |v, _| v.shown().iter().map(|e| e.kind).collect());
    assert_eq!(kinds, [mock::EventKind::FailedPin; 2]);
    assert_eq!(focused(cx), "button:Show: Failed PIN attempts");

    tab(cx);
    assert_eq!(focused(cx), "event:3 failed PIN attempts");
    key(cx, "down");
    assert_eq!(focused(cx), "event:1 failed PIN attempt");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.dialog_open()));
    assert_eq!(focused(cx), "button:Got it");
    press(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.dialog_open()));
    assert_eq!(focused(cx), "event:1 failed PIN attempt");
    tab(cx);
    assert_eq!(focused(cx), "button:This wasn't me");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.dialog_open()));
    key(cx, "escape");
    assert!(!view.read_with(cx, |v, _| v.dialog_open()));
}

#[gpui::test]
fn every_page_draws_every_state(cx: &mut TestAppContext) {
    use kizuna_ui_kit::screen::{ScreenState, set_state};
    let (page, cx) = open(cx);
    for s in SCREENS {
        page.update_in(cx, |p, w, cx| p.select(s.id, w, cx));
        for state in ScreenState::ALL {
            cx.update(|_, cx| set_state(state, cx));
            cx.run_until_parked();
            let selector: &'static str =
                Box::leak(format!("{}:{}", s.id, state.id()).into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{selector}");
        }
        cx.update(|_, cx| set_state(ScreenState::Populated, cx));
    }
}
