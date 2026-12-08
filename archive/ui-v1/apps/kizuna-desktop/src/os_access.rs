//! The OS side of accessibility (slice 1.3): the settings the UI follows and
//! turning on a window's accessibility tree.
//!
//! macOS uses safe `objc2-app-kit` bindings only (the workspace forbids
//! `unsafe`). Windows and Linux report defaults for now; GPUI's own
//! `text_scale_factor` is still honoured there.

use gpui::{App, Window};
use kizuna_ui_kit::a11y::OsPrefs;

/// Reduce motion, increase contrast, reduce transparency and text size.
#[must_use]
pub fn os_prefs(cx: &App) -> OsPrefs {
    let text_scale = cx.text_scale_factor();
    #[cfg(target_os = "macos")]
    {
        let ws = objc2_app_kit::NSWorkspace::sharedWorkspace();
        OsPrefs {
            reduce_motion: ws.accessibilityDisplayShouldReduceMotion(),
            increase_contrast: ws.accessibilityDisplayShouldIncreaseContrast(),
            reduce_transparency: ws.accessibilityDisplayShouldReduceTransparency(),
            text_scale,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        OsPrefs {
            text_scale,
            ..OsPrefs::default()
        }
    }
}

/// Asks every window for its accessibility children, as VoiceOver does; GPUI's
/// AccessKit adapter then starts building the tree (from the next frame).
#[must_use]
pub fn activate(_window: &Window) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSAccessibility, NSApplication};
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return false;
        };
        for window in NSApplication::sharedApplication(mtm).windows().iter() {
            if let Some(view) = window.contentView() {
                let _children = view.accessibilityChildren();
            }
        }
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Registers both with the UI kit (call once at start-up).
pub fn install(cx: &mut App) {
    kizuna_ui_kit::a11y::set_activator(activate, cx);
    kizuna_ui_kit::a11y::set_prefs_source(os_prefs, cx);
}
