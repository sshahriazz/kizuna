//! The picker's keyboard (docs/04 §8.8.4's table; §11.2 composite widgets).
//!
//! - **The grid** is one Tab stop: the arrows move one cell in reading order (across rows and
//!   headings), Home and End to the row's ends, Page Up and Page Down by the rows in view, ⌘↑ ⌘↓
//!   (Ctrl+Home, Ctrl+End) to the first and last emoji; Enter or Space picks and closes,
//!   Shift+Enter picks and stays; ⌥Enter, Shift+F10 or a right-click open the variants.
//! - **The panel:** ↓ in the search field goes to the grid's first cell; typing anywhere else
//!   goes to the search field; Esc clears a search before it closes the picker (the field
//!   clears its own; the layer closes).
//! - **The popovers** on the grid (`tones.rs`) take the arrows, Enter, Space and Esc while open.
//!
//! The grid listens to key presses rather than the kit's list actions: GPUI dispatches a
//! binding's action first and falls through to key listeners when no view handles it, and the
//! grid sets no roving context, so ↑ ↓ Home End reach it as keys.

use gpui::{Context, KeyDownEvent, Window};

use super::model::Move;
use super::{Aside, EmojiPicker};
use crate::Dismiss;
use crate::text_editor::MoveDown;

/// A key that types text: one printable character, no command modifier.
fn typed(event: &KeyDownEvent) -> Option<&str> {
    let keystroke = &event.keystroke;
    let m = &keystroke.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return None;
    }
    keystroke.key_char.as_deref().filter(|c| {
        c.chars().count() == 1 && !c.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

impl EmojiPicker {
    /// A key on the grid.
    pub(super) fn on_grid_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let m = keystroke.modifiers;
        let rows = self.rows_in_view(cx);
        let step = match keystroke.key.as_str() {
            "left" => Some(Move::Left),
            "right" => Some(Move::Right),
            "up" if m.platform => Some(Move::First),
            "down" if m.platform => Some(Move::Last),
            "up" => Some(Move::Up),
            "down" => Some(Move::Down),
            "home" if m.control => Some(Move::First),
            "end" if m.control => Some(Move::Last),
            "home" => Some(Move::RowStart),
            "end" => Some(Move::RowEnd),
            "pageup" => Some(Move::PageUp(rows)),
            "pagedown" => Some(Move::PageDown(rows)),
            _ => None,
        };
        if let Some(step) = step {
            let to = self.grid.step(self.cursor, step);
            self.go(to, cx);
            cx.stop_propagation();
            return;
        }
        match keystroke.key.as_str() {
            "enter" if m.alt => self.open_variants(self.cursor, window, cx),
            "enter" => self.pick(self.cursor, m.shift, window, cx),
            "space" if !m.shift => self.pick(self.cursor, false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// A key anywhere in the panel that nothing inside took: typing goes to the search field.
    pub(super) fn on_panel_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.field.read(cx).editor().read(cx).focus_handle().clone();
        if field.is_focused(window) || self.aside.is_some() {
            return;
        }
        let Some(text) = typed(event) else {
            return;
        };
        let text = text.to_owned();
        window.focus(&field, cx);
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.type_text(&text, window, cx));
        cx.stop_propagation();
    }

    /// ↓ in the search field (it passes ↑ ↓ on): into the grid, on its first cell.
    pub(super) fn on_field_down(
        &mut self,
        _: &MoveDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.grid.is_empty() {
            return;
        }
        window.focus(&self.grid_focus, cx);
        self.go(0, cx);
    }

    /// Esc outside the field: clears a search first, then goes on to close the picker.
    pub(super) fn on_dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        if self.query.is_empty() {
            cx.propagate();
            return;
        }
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.clear(window, cx));
    }

    /// A key while a popover is open on the grid: the arrows move in it, Enter or Space
    /// chooses. (Esc is the kit's `Dismiss`, which the popover takes first: `tones.rs`.)
    pub(super) fn on_aside_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(aside) = self.aside else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        match (aside, key) {
            (Aside::Tones { cursor }, "left" | "up") => self.tone_to(cursor.saturating_sub(1), cx),
            (Aside::Tones { cursor }, "right" | "down") => self.tone_to(cursor + 1, cx),
            (Aside::Tones { .. }, "enter" | "space") => self.close_aside(window, cx),
            (Aside::Variants { cell, cursor }, _) => {
                let step = match key {
                    "left" => Move::Left,
                    "right" => Move::Right,
                    "up" => Move::Up,
                    "down" => Move::Down,
                    "home" => Move::RowStart,
                    "end" => Move::RowEnd,
                    "enter" | "space" => {
                        self.pick_variant(cell, cursor, shift && key == "enter", window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    _ => return,
                };
                let to = self.variants_grid(cell).step(cursor, step);
                self.aside = Some(Aside::Variants { cell, cursor: to });
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
