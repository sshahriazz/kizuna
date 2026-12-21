use gpui::TestAppContext;
use kizuna_client_core::backend::preferences::{
    Contrast as WireContrast, Density as WireDensity, Identity as WireIdentity, Mode as WireMode,
};
use kizuna_session::{Preferences as Synced, Prefs};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::shortcuts::ShortcutRegistry;
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity};

use super::{
    Change, apply_synced, change, from_saved, from_synced, install, saved, someone_else, to_saved,
};

/// A state folder of this test's own.
fn scratch(name: &str) -> Prefs {
    let dir = std::env::temp_dir().join(format!(
        "kizuna-settings-appearance-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    Prefs::at(dir)
}

#[test]
fn what_this_device_keeps_comes_back_as_it_was() {
    let chosen = Preferences {
        identity: Some(Identity::Sumi),
        mode: Mode::Dark,
        contrast: Contrast::High,
        density: Density::Compact,
    };
    assert_eq!(from_saved(&to_saved(chosen)), chosen);
    assert_eq!(
        from_saved(&to_saved(Preferences::default())),
        Preferences::default()
    );
    assert_eq!(
        saved(None),
        Preferences::default(),
        "nothing kept: the defaults"
    );
}

#[test]
fn the_synced_preferences_show_as_the_server_says() {
    let mut synced = Synced::default();
    assert_eq!(from_synced(&synced), Preferences::default());
    synced.0.identity = Some(i32::from(WireIdentity::Washi));
    synced.0.mode = Some(i32::from(WireMode::Light));
    synced.0.contrast = Some(i32::from(WireContrast::High));
    synced.0.density = Some(i32::from(WireDensity::Compact));
    assert_eq!(
        from_synced(&synced),
        Preferences {
            identity: Some(Identity::Washi),
            mode: Mode::Light,
            contrast: Contrast::High,
            density: Density::Compact,
        }
    );
    // Not set, or a value this build doesn't know: the default.
    synced.0.identity = Some(i32::from(WireIdentity::Unspecified));
    synced.0.mode = Some(99);
    let shown = from_synced(&synced);
    assert_eq!((shown.identity, shown.mode), (None, Mode::System));
}

#[gpui::test]
fn a_change_shows_at_once_and_is_kept_on_this_device(cx: &mut TestAppContext) {
    let prefs = scratch("choice");
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        install(Some(prefs.clone()), cx);
        change(Change::Identity(Identity::Washi), cx);
        change(Change::Mode(Mode::Dark), cx);
        change(Change::TextSize(120), cx);
        assert!((kizuna_ui_kit::a11y::prefs(cx).text_scale() - 1.2).abs() < 0.001);
        let shown = theme::preferences(cx);
        assert_eq!(
            (shown.identity, shown.mode),
            (Some(Identity::Washi), Mode::Dark)
        );
    });
    let kept = saved(Some(&prefs));
    assert_eq!(
        (kept.identity, kept.mode),
        (Some(Identity::Washi), Mode::Dark)
    );
    let _ = std::fs::remove_dir_all(prefs.dir());
}

/// The keys `id` has now.
fn keys(cx: &gpui::App, id: &str) -> Option<String> {
    cx.try_global::<ShortcutRegistry>()
        .and_then(|r| r.keys(id).map(str::to_owned))
}

/// Another device's preferences with these shortcuts.
fn with_keys(pairs: &[(&str, &str)]) -> Synced {
    let mut synced = Synced::default();
    synced.0.keybindings = pairs
        .iter()
        .map(|(id, keys)| ((*id).to_owned(), (*keys).to_owned()))
        .collect();
    synced
}

const BIGGER: &str = "kit.text-bigger";
const SMALLER: &str = "kit.text-smaller";

#[gpui::test]
fn shortcuts_from_another_device_replace_these_whole(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        install(None, cx);
        let (bigger, smaller) = (keys(cx, BIGGER), keys(cx, SMALLER));
        // Rebound there: rebound here.
        apply_synced(&with_keys(&[(BIGGER, "secondary-shift-b")]), cx);
        assert_eq!(keys(cx, BIGGER).as_deref(), Some("secondary-shift-b"));
        // Reset there (gone from the map): reset here.
        apply_synced(&with_keys(&[]), cx);
        assert_eq!(keys(cx, BIGGER), bigger);
        // Swapped there: swapped here (neither refused as the other's).
        let (b, s) = (bigger.clone().unwrap(), smaller.clone().unwrap());
        apply_synced(
            &with_keys(&[(BIGGER, s.as_str()), (SMALLER, b.as_str())]),
            cx,
        );
        assert_eq!(
            (keys(cx, BIGGER), keys(cx, SMALLER)),
            (smaller.clone(), bigger.clone())
        );
        // Someone else signs in: the last person's shortcuts go.
        someone_else(Some("someone else".into()), cx);
        assert_eq!((keys(cx, BIGGER), keys(cx, SMALLER)), (bigger, smaller));
    });
}

#[gpui::test]
fn a_text_size_step_here_survives_another_preferences_change(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        install(None, cx);
        let mut synced = Synced::default();
        synced.0.text_size_percent = Some(100);
        apply_synced(&synced, cx);
        // ⌘+ here (the simulation: nothing sent), then another field changes there.
        a11y::step_text_scale(1, cx);
        synced.0.identity = Some(i32::from(WireIdentity::Washi));
        apply_synced(&synced, cx);
        assert!((a11y::prefs(cx).text_scale() - 1.1).abs() < 0.001);
        // The size itself changed there: it shows here.
        synced.0.text_size_percent = Some(120);
        apply_synced(&synced, cx);
        assert!((a11y::prefs(cx).text_scale() - 1.2).abs() < 0.001);
    });
}

#[gpui::test]
fn underline_links_and_focus_rings_apply_here_and_follow_another_device(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        install(None, cx);
        let now = |cx: &gpui::App| {
            let p = a11y::prefs(cx);
            (p.underline_links, p.focus_rings)
        };
        assert_eq!(now(cx), (false, false), "off until asked");
        change(Change::UnderlineLinks(true), cx);
        change(Change::FocusRings(true), cx);
        assert_eq!(now(cx), (true, true), "applied at once");
        // Another device turns them off (not set there means off too).
        let mut synced = Synced::default();
        synced.0.underline_links = Some(false);
        apply_synced(&synced, cx);
        assert_eq!(now(cx), (false, false));
        synced.0.focus_rings = Some(true);
        apply_synced(&synced, cx);
        assert_eq!(now(cx), (false, true));
    });
}
