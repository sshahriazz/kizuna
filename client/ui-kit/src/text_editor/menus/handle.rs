//! The block handle (docs/04 §9.3 *Block handle*; v1's, ported): ⠿ (a character, not an icon)
//! in `small` `text-muted`, in the `space-6` gutter left of the rich, editable editor's text, one
//! line tall, beside the line under the pointer. `bg-hover` under the pointer, with an open hand;
//! its hit area is the whole gutter wide and at least the minimum target tall, centred on the
//! line (§4). Pressing it and letting go opens the block menu; dragging it moves the block (or
//! the selected blocks): [`super::reorder`] draws the drag (§7.3 rows 64, 66, 67) and a
//! `line-selected` drop line in `accent-solid` shows where it lands. Mouse only: the keyboard
//! moves blocks with ⌥⇧↑ ↓ and the menus' Block commands, so the handle is no Tab stop and
//! screen readers don't hear it. A read-only field has no handle.
//!
//! The release is the field's (its mouse-up listeners, registered on every enabled field), so
//! a press and release with no frame between is still a click; the pointer's moves while the
//! handle is held are the window's, from the next frame.

use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Styled as _,
    Window, canvas, div,
};

use super::reorder::{BlockDrag, top};
use crate::text_editor::TextEditor;
use crate::{ActiveTheme as _, TypographyExt as _};

impl TextEditor {
    /// Whether the field has block handles (and a block menu): rich and editable.
    pub(super) fn has_handles(&self) -> bool {
        self.editor.config().rich && self.editable()
    }

    /// The pointer moved over the field: the handle follows the line under it.
    pub(in crate::text_editor) fn track_hover(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.has_handles() || self.drag.is_some() || self.menus.drag.is_some() {
            return;
        }
        let line = self.line_at_y(position.y).map(|(line, _)| line);
        if self.menus.hover_line != line {
            self.menus.hover_line = line;
            cx.notify();
        }
    }

    /// The line under window y `y`, and where blocks dropped there land (the line they would
    /// sit before).
    fn line_at_y(&self, y: Pixels) -> Option<(usize, usize)> {
        let laid = self.layout.as_ref()?;
        let local = y - laid.origin.y + laid.scroll_y;
        let lh = laid.line_height;
        let line = laid.lines.iter().rposition(|l| l.top <= local).unwrap_or(0);
        let drop = laid
            .lines
            .iter()
            .position(|l| local < l.top + l.height(lh) / 2.0)
            .unwrap_or(laid.lines.len());
        Some((line, drop))
    }

    /// The pointer moved while the handle is held: past the drag threshold the blocks are
    /// picked up, and the drop line and the preview follow it. A move with the button up means
    /// the release was missed: the press ends quietly, no block menu and any picked-up blocks
    /// back where they were.
    fn drag_block(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut drag) = self.menus.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.cancel_block_drag(cx);
            return;
        }
        drag.pointer = e.position;
        // A press that wanders less than the gutter's inset is still a click.
        if !drag.moved && (e.position.y - drag.start_y).abs() > cx.theme().space.s1 {
            self.pick_up(&mut drag, window, cx);
        }
        if let Some((_, target)) = self.line_at_y(e.position.y) {
            drag.target = target;
        }
        self.menus.drag = Some(drag);
        cx.notify();
    }

    /// The left button let go (the field's mouse-up, over it or anywhere else) while a handle
    /// is held: a drag drops the blocks at the drop line (or, let go outside the field, puts
    /// them back), a click opens the block menu.
    pub(in crate::text_editor) fn finish_block_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.menus.drag else {
            return;
        };
        if !drag.moved {
            self.cancel_block_drag(cx);
            self.block_menu(drag.line, position, window, cx);
        } else if self.menus.frame.get().contains(&position) {
            self.drop_blocks(drag, window, cx);
        } else {
            self.cancel_block_drag(cx);
        }
        cx.notify();
    }

    /// The handle beside the hovered (or pressed) line and, while dragging, the drop line and
    /// the preview; placed in the frame around the field, scrolled with the text. While the
    /// handle is held the window's pointer moves are the drag's; while it shows, leaving the
    /// field hides it.
    pub(super) fn handle_elements(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !self.has_handles() {
            self.menus.drag = None;
            self.menus.reorder = None;
            self.menus.hover_line = None;
            return out;
        }
        let Some(laid) = self.layout.clone() else {
            return out;
        };
        let theme = std::sync::Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let frame = self.menus.frame.get();
        // Where the text starts in the frame, and how far it is scrolled.
        let text = laid.origin - frame.origin;
        let lh = laid.line_height;
        let (scroll, visible) = (laid.scroll_y, laid.visible_height);
        let in_view = |y: Pixels, h: Pixels| y + h > scroll && y < scroll + visible;
        let editor = cx.weak_entity();
        if let Some(drag) = self.menus.drag {
            if drag.moved {
                let y = top(&laid, drag.target).min(scroll + visible).max(scroll);
                out.push(
                    div()
                        .debug_selector(|| "block-drop-line".to_owned())
                        .absolute()
                        .top(text.y + y - scroll - theme.line.selected / 2.)
                        .left(text.x)
                        .w(laid.width)
                        .h(theme.line.selected)
                        .bg(c.accent_solid)
                        .into_any_element(),
                );
                out.push(Self::drag_preview(&laid, &drag, &theme));
            }
            let moves = editor.clone();
            let moved = drag.moved;
            out.push(
                canvas(
                    |_, _, _| {},
                    move |_, (), window, _| {
                        if moved {
                            window.set_window_cursor_style(CursorStyle::ClosedHand);
                        }
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                moves.update(cx, |t, cx| t.drag_block(e, window, cx)).ok();
                            }
                        });
                    },
                )
                .absolute()
                .size_0()
                .into_any_element(),
            );
        } else if self.menus.hover_line.is_some() {
            let leaves = editor.clone();
            out.push(
                canvas(
                    |_, _, _| {},
                    move |_, (), window, _| {
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble && !frame.contains(&e.position) {
                                leaves
                                    .update(cx, |t, cx| {
                                        if t.menus.hover_line.take().is_some() {
                                            cx.notify();
                                        }
                                    })
                                    .ok();
                            }
                        });
                    },
                )
                .absolute()
                .size_0()
                .into_any_element(),
            );
        }
        // While blocks are dragged their handle goes with them (the preview).
        let line = match self.menus.drag {
            Some(drag) if drag.moved => None,
            Some(drag) => Some(drag.line),
            None => self.menus.hover_line,
        };
        let Some((i, line_top)) = line
            .and_then(|i| laid.lines.get(i).map(|l| (i, l.top)))
            .filter(|&(_, top)| in_view(top, lh))
        else {
            return out;
        };
        // The hit area: the whole gutter, the minimum target tall (or the line), centred.
        let tall = lh.max(theme.size.min_target);
        let presses = editor;
        out.push(
            div()
                .id("block-handle")
                .debug_selector(|| "block-handle".to_owned())
                .group("block-handle")
                .absolute()
                .top(text.y + line_top - scroll - (tall - lh) / 2.)
                .left(text.x - s.s6)
                .w(s.s6)
                .h(tall)
                .flex()
                .items_center()
                .cursor(CursorStyle::OpenHand)
                .child(
                    div()
                        .ml(s.s1)
                        .w(s.s4)
                        .h(lh)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.radius.sm)
                        .type_style(&theme.text.small)
                        .text_color(c.text_muted)
                        .group_hover("block-handle", |style| style.bg(c.bg_hover))
                        .child("⠿"),
                )
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    presses
                        .update(cx, |t, cx| {
                            window.focus(&t.focus, cx);
                            t.menus.drag = Some(BlockDrag::new(i, e.position));
                            cx.notify();
                        })
                        .ok();
                })
                .into_any_element(),
        );
        out
    }
}
