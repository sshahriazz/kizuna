//! The shortcut registry (docs/04 §11.2): one place that knows every shortcut.
//!
//! Each shortcut has a stable id, a label, a category and default keys. People can rebind any
//! of them (Settings → Keybindings); a rebinding that would collide with another shortcut in
//! the same key context, isn't a real key, or is a plain character without ⌘, Ctrl or ⌥ is
//! refused. The registry gives GPUI its key bindings, and gives the ⌘/ sheet, tooltips, menus
//! and screen readers (`aria-keyshortcuts`) the keys as each OS writes them.
//!
//! The registry is app-wide; the kit registers its own ([`actions::kit_shortcuts`]) in its
//! `init`. Apps and features add theirs with [`register`], then call [`apply`] once.

pub mod actions;
mod key_cap;
mod label;
mod registry;
#[cfg(test)]
mod tests;

use gpui::{App, Keystroke, OperatingSystem};

pub use key_cap::{KeyCap, key_cap, key_caps};
pub use label::{key_label, spoken_label};
pub use registry::{Conflict, RebindError, Shortcut, ShortcutRegistry};

/// Registers the kit's shortcuts and binds them; a second call does nothing.
pub(crate) fn init(cx: &mut App) {
    let registered = cx
        .try_global::<ShortcutRegistry>()
        .is_some_and(|r| r.get(actions::SHOW_SHORTCUTS).is_some());
    if !registered {
        register(cx, actions::kit_shortcuts());
        apply(cx);
    }
}

/// Adds shortcuts to the app's registry (call [`apply`] afterwards).
pub fn register(cx: &mut App, shortcuts: impl IntoIterator<Item = Shortcut>) {
    let registry = cx.default_global::<ShortcutRegistry>();
    for s in shortcuts {
        registry.register(s);
    }
}

/// Replaces the app's key bindings with the registry's: every binding comes from it.
pub fn apply(cx: &mut App) {
    let bindings = cx
        .try_global::<ShortcutRegistry>()
        .map(|registry| registry.key_bindings(cx))
        .unwrap_or_default();
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

/// Rebinds a shortcut and applies the result at once.
///
/// # Errors
/// See [`RebindError`].
pub fn rebind(cx: &mut App, id: &str, keys: &str) -> Result<(), RebindError> {
    let os = cx.platform_info().os;
    cx.default_global::<ShortcutRegistry>()
        .rebind(id, keys, os)?;
    apply(cx);
    Ok(())
}

/// Whether shortcut `id` may take `keys` ([`ShortcutRegistry::check`]), changing nothing.
///
/// # Errors
/// See [`RebindError`].
pub fn check(cx: &App, id: &str, keys: &str) -> Result<(), RebindError> {
    let os = cx.platform_info().os;
    cx.try_global::<ShortcutRegistry>()
        .ok_or_else(|| RebindError::UnknownShortcut(id.to_owned()))?
        .check(id, keys, os)
        .map(|_| ())
}

/// Another shortcut whose keys are exactly `keys` ([`ShortcutRegistry::taken_by`]).
#[must_use]
pub fn taken_by(cx: &App, id: &str, keys: &str) -> Option<&'static str> {
    let os = cx.platform_info().os;
    cx.try_global::<ShortcutRegistry>()?.taken_by(id, keys, os)
}

/// Makes `overrides` the whole set of rebindings and applies the result
/// ([`ShortcutRegistry::replace`]); the pairs refused come back.
pub fn replace<'a>(
    cx: &mut App,
    overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<(String, RebindError)> {
    let os = cx.platform_info().os;
    let refused = cx
        .default_global::<ShortcutRegistry>()
        .replace(overrides, os);
    apply(cx);
    refused
}

/// `stroke` as a binding every OS reads the same way: ⌘ on macOS and Ctrl elsewhere written
/// `secondary-` (docs/04 §11.2), so keys recorded on one OS mean the same on another.
#[must_use]
pub fn portable(stroke: &Keystroke, os: OperatingSystem) -> String {
    let mut rest = stroke.clone();
    let primary = if os == OperatingSystem::Mac {
        &mut rest.modifiers.platform
    } else {
        &mut rest.modifiers.control
    };
    if !std::mem::replace(primary, false) {
        return stroke.unparse(os);
    }
    format!("secondary-{}", rest.unparse(os))
}

/// Puts a shortcut back to its default keys and applies the result.
pub fn reset(cx: &mut App, id: &str) {
    cx.default_global::<ShortcutRegistry>().reset(id);
    apply(cx);
}

/// The keys of `id` as shown to people (`⌘/`), if bound.
#[must_use]
pub fn display(cx: &App, id: &str) -> Option<String> {
    cx.try_global::<ShortcutRegistry>()?
        .display(id, cx.platform_info().os)
}

/// The keys of `id` for `aria-keyshortcuts` (`Meta+/`), if bound.
#[must_use]
pub fn aria_keys(cx: &App, id: &str) -> Option<String> {
    cx.try_global::<ShortcutRegistry>()?
        .aria_keys(id, cx.platform_info().os)
}
