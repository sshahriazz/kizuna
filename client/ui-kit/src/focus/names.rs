//! What each focusable control is called (`"button:Retry"`), recorded as controls draw, so a
//! test can ask what has focus on any screen. Debug builds only: release builds record nothing
//! and format nothing.
//!
//! Controls draw in the same order every frame, so the record keeps a cursor that follows the
//! draw order: naming the control the cursor expects is one comparison, not a scan. A scan
//! happens only when the order changed (a control appeared, moved or went).

use gpui::{App, FocusHandle, Global, SharedString, WeakFocusHandle, Window};

#[derive(Default)]
struct Names {
    list: Vec<(WeakFocusHandle, SharedString)>,
    /// Where the next name is expected in `list`.
    cursor: usize,
}

impl Global for Names {}

/// The record is pruned of controls that are gone each time it reaches a power of two from
/// here on.
const PRUNE_FROM: usize = 512;

impl Names {
    fn record(&mut self, handle: &FocusHandle, name: SharedString) {
        let at = match self.list.get(self.cursor) {
            Some((h, _)) if h == handle => Some(self.cursor),
            _ => self.list.iter().position(|(h, _)| h == handle),
        };
        match at {
            Some(i) => {
                if let Some(entry) = self.list.get_mut(i) {
                    if entry.1 != name {
                        entry.1 = name;
                    }
                }
                self.cursor = i + 1;
            }
            None => {
                if self.list.len() >= PRUNE_FROM && self.list.len().is_power_of_two() {
                    self.list.retain(|(h, _)| h.upgrade().is_some());
                }
                self.list.push((handle.downgrade(), name));
                self.cursor = self.list.len();
            }
        }
    }

    fn has(&self, handle: &FocusHandle) -> bool {
        self.list.iter().any(|(h, _)| h == handle)
    }
}

/// Records that `handle` belongs to the control `name` (`"kind:label"`), so tests can ask
/// what has focus ([`focused_name`]) on any screen. The kit's controls call this themselves;
/// call it for focusable things you build.
pub fn name(handle: &FocusHandle, name: impl Into<SharedString>, cx: &mut App) {
    if cfg!(debug_assertions) {
        cx.default_global::<Names>().record(handle, name.into());
    }
}

/// [`name`], with the name built only when names are kept (debug builds): for names formatted
/// each frame, which release builds would otherwise format and throw away.
pub fn name_with(handle: &FocusHandle, name: impl FnOnce() -> String, cx: &mut App) {
    if cfg!(debug_assertions) {
        self::name(handle, name(), cx);
    }
}

/// [`name_with`] unless `handle` already has a name: what a component calls itself when its
/// caller hasn't named it (callers draw first).
pub fn name_unless_named(handle: &FocusHandle, name: impl FnOnce() -> String, cx: &mut App) {
    if cfg!(debug_assertions) && !cx.try_global::<Names>().is_some_and(|n| n.has(handle)) {
        self::name(handle, name(), cx);
    }
}

/// The name of the focused control (see [`name`]), if it has one.
#[must_use]
pub fn focused_name(window: &Window, cx: &App) -> Option<SharedString> {
    let focused = window.focused(cx)?;
    cx.try_global::<Names>()?
        .list
        .iter()
        .find(|(h, _)| *h == focused)
        .map(|(_, n)| n.clone())
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[gpui::test]
    fn names_follow_the_draw_order_and_rename_in_place(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let handles: Vec<FocusHandle> = (0..3).map(|_| cx.focus_handle()).collect();
            for (i, h) in handles.iter().enumerate() {
                name(h, format!("button:{i}"), cx);
            }
            // The next frame: same order, one renamed.
            name(&handles[0], "button:0", cx);
            assert_eq!(cx.global::<Names>().cursor, 1, "found where expected");
            name(&handles[1], "button:one", cx);
            name(&handles[2], "button:2", cx);
            let names = &cx.global::<Names>().list;
            assert_eq!(names.len(), 3, "nothing recorded twice");
            assert_eq!(names[1].1.as_ref(), "button:one");
            // Out of order: still found.
            name(&handles[0], "button:zero", cx);
            assert_eq!(cx.global::<Names>().cursor, 1);
            assert_eq!(cx.global::<Names>().list[0].1.as_ref(), "button:zero");
            name_unless_named(&handles[2], || "never".into(), cx);
            assert_eq!(cx.global::<Names>().list[2].1.as_ref(), "button:2");
        });
    }
}
