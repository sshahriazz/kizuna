//! The pointer: a press places the caret (two select a word, three a line), a drag extends
//! the selection by what the press selected, and the wheel scrolls a field taller than its
//! box. Ctrl-click on macOS opens the context menu, and moving over the rich editor shows the
//! hovered line's block handle (the menus' side, K8b, is in `menus`).

use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent,
    Window, point, px,
};

use super::TextEditor;

impl TextEditor {
    /// The document offset under window position `position`, as last drawn.
    pub(super) fn index_at(&self, position: Point<Pixels>) -> Option<usize> {
        let laid = self.layout.as_ref()?;
        let local = position - laid.origin + point(laid.scroll_x, laid.scroll_y);
        Some(laid.index_for(local))
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        if Self::is_context_click(&event.modifiers) {
            // The menu takes focus: the field's own focus-on-press must not take it back.
            window.prevent_default();
            cx.stop_propagation();
            self.context_menu_at(event.position, window, cx);
            return;
        }
        window.focus(&self.focus, cx);
        let Some(pos) = self.index_at(event.position) else {
            return;
        };
        self.apply(window, cx, false, |this| {
            match event.click_count {
                2 => this.editor.select_word_at(pos),
                n if n >= 3 => this.editor.select_line_at(pos),
                _ => this.editor.move_to(pos, event.modifiers.shift),
            }
            let sel = this.editor.selection();
            this.drag = Some(if event.click_count >= 2 {
                sel.range()
            } else {
                sel.anchor..sel.anchor
            });
        });
    }

    pub(super) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.track_hover(event.position, cx);
        let Some(anchor) = self.drag.clone() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let Some(pos) = self.index_at(event.position) else {
            return;
        };
        self.apply(window, cx, false, |this| {
            if pos < anchor.start {
                this.editor.select(anchor.end, pos);
            } else {
                this.editor.select(anchor.start, pos.max(anchor.end));
            }
        });
    }

    /// The left button let go, over the field or anywhere else (registered on every enabled
    /// field, so a press and release with no frame between is still seen): a selection drag
    /// ends, and so does a press on a block handle.
    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.take().is_some() {
            // What waits for the drag to end (the selection toolbar, K8b) shows now.
            cx.notify();
        }
        self.finish_block_drag(event.position, window, cx);
    }

    /// The wheel over a field taller than its box scrolls the field and nothing else, even at
    /// its top or bottom (a swipe and its momentum never carry on into the page). A field
    /// that fits lets it through.
    pub(super) fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(laid) = self.layout.as_ref() else {
            return;
        };
        let max = (laid.height - laid.visible_height).max(px(0.0));
        if max <= px(0.0) {
            return;
        }
        cx.stop_propagation();
        let dy = event.delta.pixel_delta(laid.line_height).y;
        let to = (self.scroll_y - dy).max(px(0.0)).min(max);
        if to != self.scroll_y {
            self.scroll_y = to;
            self.follow_caret = false;
            cx.notify();
        }
    }
}
