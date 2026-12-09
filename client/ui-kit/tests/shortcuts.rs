//! The shortcut registry driving a headless window: rebinding takes effect at once, a
//! conflicting one is refused, keys show the way the OS writes them, and the kit sets itself
//! up once (docs/04 §11.2, *Shortcuts* and *Rebinding rules*).

mod focus_support;

use focus_support::{open, press, text_scale};
use gpui::{OperatingSystem, TestAppContext};
use kizuna_ui_kit::shortcuts::{self, RebindError};
use kizuna_ui_kit::theme::Preferences;

#[gpui::test]
fn a_rebound_shortcut_works_at_once_and_shows_its_new_keys(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    let mac = cx.update(|_, cx| cx.platform_info().os == OperatingSystem::Mac);
    let shown = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            (
                shortcuts::display(cx, "kit.text-bigger"),
                shortcuts::aria_keys(cx, "kit.text-bigger"),
            )
        })
    };
    let (keys, aria) = shown(cx);
    assert_eq!(keys.as_deref(), Some(if mac { "⌘=" } else { "Ctrl+=" }));
    assert_eq!(
        aria.as_deref(),
        Some(if mac { "Meta+=" } else { "Control+=" })
    );

    cx.update(|_, cx| shortcuts::rebind(cx, "kit.text-bigger", "alt-="))
        .unwrap();
    press(cx, "alt-=");
    assert!((text_scale(cx).0 - 1.1).abs() < 1e-4, "the new keys work");
    press(cx, "secondary-=");
    assert!(
        (text_scale(cx).0 - 1.1).abs() < 1e-4,
        "the old keys no longer do"
    );
    let (keys, aria) = shown(cx);
    assert_eq!(keys.as_deref(), Some(if mac { "⌥=" } else { "Alt+=" }));
    assert_eq!(aria.as_deref(), Some("Alt+="));

    cx.update(|_, cx| shortcuts::reset(cx, "kit.text-bigger"));
    press(cx, "secondary-=");
    assert!((text_scale(cx).0 - 1.2).abs() < 1e-4, "the default is back");
}

#[gpui::test]
fn a_conflicting_rebinding_is_refused_and_changes_nothing(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    let refused = cx.update(|_, cx| shortcuts::rebind(cx, "kit.text-bigger", "secondary-0"));
    assert_eq!(
        refused,
        Err(RebindError::Conflict {
            keys: "secondary-0".into(),
            with: "Text size as the system's",
        })
    );
    press(cx, "secondary-=");
    assert!(
        (text_scale(cx).0 - 1.1).abs() < 1e-4,
        "still bound as before"
    );
}

#[gpui::test]
fn the_kit_sets_itself_up_once(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    // A second init (a test helper, a second app entry point) changes nothing: one step per
    // key press, no shortcut registered twice.
    cx.update(|_, cx| kizuna_ui_kit::init(Preferences::default(), cx));
    press(cx, "secondary-=");
    assert!((text_scale(cx).0 - 1.1).abs() < 1e-4, "one step, not two");
    let count = cx.update(|_, cx| {
        cx.global::<shortcuts::ShortcutRegistry>()
            .all()
            .iter()
            .filter(|s| s.id == "kit.text-bigger")
            .count()
    });
    assert_eq!(count, 1);
}
