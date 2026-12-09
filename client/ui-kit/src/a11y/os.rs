//! The OS side of accessibility: reading the settings GPUI doesn't (reduce motion and increase
//! contrast; GPUI reads only the text size) and turning on a window's accessibility tree.
//!
//! macOS reads them through `objc2-app-kit`'s safe bindings (`NSWorkspace`'s
//! `accessibilityDisplayShould…`), the same crates and versions GPUI's macOS backend uses, so
//! nothing new enters the build; the workspace forbids `unsafe`, and none is needed. Windows
//! and Linux report GPUI's text size and defaults for the rest: a known gap until V4.6 (macOS
//! first, owner 2026-12-08).
//!
//! Nothing here runs unless the app asks ([`use_os_settings`]): tests keep the defaults, so a
//! developer's own OS settings never change a test's result.

use gpui::{App, Global, Window};

use super::prefs::{OsPrefs, set_prefs_source};

/// Turns on a window's accessibility tree, as assistive technology would. Returns `false`
/// where the platform can't.
pub type Activator = fn(&Window) -> bool;

struct ActivatorSlot(Activator);

impl Global for ActivatorSlot {}

/// Registers how this platform turns on a window's accessibility tree.
pub fn set_activator(activator: Activator, cx: &mut App) {
    cx.set_global(ActivatorSlot(activator));
}

/// Turns on the window's tree; `false` if this platform can't (tests, or no activator
/// registered). GPUI builds the tree only while something asks for it; it appears from the
/// next frame on.
#[must_use]
pub fn activate(window: &Window, cx: &App) -> bool {
    cx.try_global::<ActivatorSlot>()
        .is_some_and(|slot| (slot.0)(window))
}

/// Follows this platform's accessibility settings and lets the inspector and the snapshot
/// tests turn the tree on. The app calls it once at start, after the kit's `init`.
pub fn use_os_settings(cx: &mut App) {
    set_activator(platform_activate, cx);
    set_prefs_source(platform_prefs, cx);
}

/// Reduce motion, increase contrast and the text size, as the OS has them now.
#[must_use]
pub fn platform_prefs(cx: &App) -> OsPrefs {
    let text_scale = cx.text_scale_factor();
    #[cfg(target_os = "macos")]
    {
        let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
        OsPrefs {
            reduce_motion: workspace.accessibilityDisplayShouldReduceMotion(),
            increase_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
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

/// Asks every window for its accessibility children, as VoiceOver does; GPUI's AccessKit
/// adapter then starts building the tree (from the next frame).
#[must_use]
pub fn platform_activate(_window: &Window) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSAccessibility as _, NSApplication};
        let Some(main_thread) = objc2::MainThreadMarker::new() else {
            return false;
        };
        for window in NSApplication::sharedApplication(main_thread)
            .windows()
            .to_vec()
        {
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
