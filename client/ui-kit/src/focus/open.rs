//! Focus when a window opens (from K5): GPUI sends keys only to the root when nothing has
//! focus, and a window opens with nothing focused, so Tab, shortcuts and screen readers would
//! find nothing to act on. Every window gives its root view (or its first control) focus as it
//! opens, with [`on_open`].

use gpui::{App, FocusHandle, Window};

/// Gives `first` focus if nothing in `window` has it yet: call it when a window opens (in
/// `open_window`'s build closure, or the root view's first render). Focus that is already
/// somewhere (a control the person reached first) stays where it is.
pub fn on_open(first: &FocusHandle, window: &mut Window, cx: &mut App) {
    if window.focused(cx).is_none() {
        window.focus(first, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::on_open;

    #[gpui::test]
    fn a_window_that_opens_gives_its_first_control_focus_once(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (first, other) = cx.update(|_, cx| (cx.focus_handle(), cx.focus_handle()));
        cx.update(|window, cx| {
            assert!(window.focused(cx).is_none());
            on_open(&first, window, cx);
            assert_eq!(window.focused(cx), Some(first.clone()));
            window.focus(&other, cx);
            on_open(&first, window, cx);
            assert_eq!(window.focused(cx), Some(other.clone()));
        });
    }
}
