use gpui::TestAppContext;
use kizuna_client_core::backend::preferences::{
    Contrast as WireContrast, Density as WireDensity, Identity as WireIdentity, Mode as WireMode,
};
use kizuna_session::{Preferences as Synced, Prefs};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity};

use super::{Choice, choose, from_saved, from_synced, install, saved, to_saved};

/// A state folder of this test's own.
fn scratch(name: &str) -> Prefs {
    let dir = std::env::temp_dir().join(format!(
        "kizuna-desktop-appearance-{name}-{}",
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
fn a_choice_in_the_menu_shows_at_once_and_is_kept_on_this_device(cx: &mut TestAppContext) {
    let prefs = scratch("choice");
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        install(Some(prefs.clone()), cx);
        choose(Choice::Identity(Identity::Washi), cx);
        choose(Choice::Mode(Mode::Dark), cx);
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
