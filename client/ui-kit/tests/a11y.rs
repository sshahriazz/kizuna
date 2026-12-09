//! The accessibility settings reaching GPUI and the theme, in a headless window (moved from
//! v1's Gallery onto the focus fixture): the text-size keys, the OS's reduce motion and
//! increase contrast, the OS text size against the person's own (docs/04 §11.1).

mod focus_support;

use std::sync::Arc;

use focus_support::{open, press, text_scale};
use gpui::{TestAppContext, VisualTestContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y::{self, OsPrefs};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::Variant;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn assert_scale(cx: &mut VisualTestContext, want: f32, why: &str) {
    let (setting, theme) = text_scale(cx);
    assert!(
        close(setting, want) && close(theme, want),
        "{why}: setting {setting}, theme {theme}, want {want}"
    );
}

#[gpui::test]
fn text_size_keys_scale_text_between_90_and_130_percent(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    let body = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.theme().text.body.size);
    let normal = body(cx);
    assert_scale(cx, 1.0, "the start");
    press(cx, "secondary-=");
    assert_scale(cx, 1.1, "one step");
    for _ in 0..5 {
        press(cx, "secondary-=");
    }
    assert_scale(cx, 1.3, "stops at 130 %");
    assert!(body(cx) > normal, "the ramp grew");
    press(cx, "secondary-0");
    assert_scale(cx, 1.0, "back to the system's size");
    assert_eq!(body(cx), normal);
    for _ in 0..3 {
        press(cx, "secondary--");
    }
    assert_scale(cx, 0.9, "stops at 90 %");
}

#[gpui::test]
fn os_settings_reduce_motion_and_raise_contrast(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    cx.update(|_, cx| {
        assert!(!cx.reduce_motion());
        assert_eq!(cx.theme().variant(), Variant::Light);
        a11y::set_os_prefs(
            OsPrefs {
                reduce_motion: true,
                increase_contrast: true,
                ..OsPrefs::default()
            },
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(cx.reduce_motion());
        assert_eq!(
            cx.theme().variant(),
            Variant::HighContrastLight,
            "contrast System follows the OS"
        );
        // An explicit choice still wins over the OS.
        theme::set_preferences(
            Preferences {
                mode: Mode::Light,
                contrast: Contrast::Standard,
                ..Preferences::default()
            },
            cx,
        );
        assert_eq!(cx.theme().variant(), Variant::Light);
        // The OS turns reduce motion off; the person's own keeps it on.
        a11y::set_reduce_motion(true, cx);
        a11y::set_os_prefs(OsPrefs::default(), cx);
        assert!(cx.reduce_motion(), "yours, though the OS has it off");
        a11y::set_reduce_motion(false, cx);
        assert!(!cx.reduce_motion());
    });
}

#[gpui::test]
fn the_os_text_size_is_followed_until_you_choose_your_own(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    let os = |text_scale| OsPrefs {
        text_scale,
        ..OsPrefs::default()
    };
    cx.update(|_, cx| a11y::set_os_prefs(os(1.2), cx));
    assert_scale(cx, 1.2, "the OS size");
    cx.update(|_, cx| a11y::set_os_prefs(os(2.0), cx));
    assert_scale(cx, 1.3, "clamped");
    cx.update(|_, cx| a11y::set_text_scale(Some(0.9), cx));
    assert_scale(cx, 0.9, "yours");
    cx.update(|_, cx| a11y::set_os_prefs(os(1.1), cx));
    assert_scale(cx, 0.9, "yours outlasts an OS change");
    press(cx, "secondary-=");
    assert_scale(cx, 1.0, "a step from yours");
    cx.update(|_, cx| a11y::set_text_scale(None, cx));
    assert_scale(cx, 1.1, "the OS's again");
}

#[gpui::test]
fn a_registered_source_is_read_at_once(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    fn reduced(_: &gpui::App) -> OsPrefs {
        OsPrefs {
            reduce_motion: true,
            ..OsPrefs::default()
        }
    }
    cx.update(|_, cx| {
        a11y::set_prefs_source(reduced, cx);
        assert!(cx.reduce_motion());
        assert!(a11y::prefs(cx).os.reduce_motion);
    });
}

#[gpui::test]
fn a_setting_that_changes_nothing_rebuilds_nothing(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    cx.update(|_, cx| {
        let before = Arc::clone(cx.theme());
        a11y::set_reduce_motion(false, cx);
        a11y::set_text_scale(Some(1.0), cx);
        a11y::set_text_scale(None, cx);
        a11y::set_os_prefs(OsPrefs::default(), cx);
        assert!(
            Arc::ptr_eq(&before, cx.theme()),
            "the same theme, no redraw"
        );
        a11y::set_text_scale(Some(1.2), cx);
        assert!(
            !Arc::ptr_eq(&before, cx.theme()),
            "a real change rebuilds it"
        );
    });
}
