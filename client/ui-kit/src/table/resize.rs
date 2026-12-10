//! Resizing a column by pointer (docs/04 §9.4 *Resize handle*): a grab area `splitter_grab`
//! wide centred on the column's right edge in the header, with the resize cursor. It shows a
//! `line-strong` line in `border-strong` while hovered and in `focus-ring` while dragged; a drag
//! follows the pointer anywhere in the window with no animation, and the owner hears the width
//! when it ends. Dragging is never the only way: ⌥← and ⌥→ resize the cursor's column
//! (`keys.rs`, WCAG 2.5.7).

use std::cell::Cell as Shared;
use std::rc::Rc;

use gpui::{
    CursorStyle, DispatchPhase, Div, InteractiveElement as _, IntoElement, MouseButton,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, SharedString, Stateful, Styled as _,
    WeakEntity, canvas, div, prelude::FluentBuilder as _,
};

use super::column::Span;
use super::state::{DataTable, Drag};
use crate::Theme;

/// Column `column`'s handle, at `span`'s right edge less the sideways scroll `scroll_x`; its
/// width now is `width`.
pub(super) fn handle(
    column: usize,
    span: Span,
    scroll_x: Pixels,
    width: Pixels,
    drag: &Rc<Shared<Option<Drag>>>,
    theme: &Theme,
) -> Stateful<Div> {
    let (grab, line) = (theme.layout.splitter_grab, theme.line.strong);
    let dragging = drag.get().is_some_and(|d| d.column == column);
    let group = SharedString::from(format!("kit-table-resize-{column}"));
    let (strong, ring) = (theme.colors.border_strong, theme.colors.focus_ring);
    let start = Rc::clone(drag);
    div()
        .id(("resize", column))
        .debug_selector(move || format!("table-resize-{column}"))
        .absolute()
        .top_0()
        .bottom_0()
        .left(span.right() - scroll_x - grab / 2.0)
        .w(grab)
        .group(group.clone())
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
            start.set(Some(Drag {
                column,
                pointer_x: e.position.x,
                width,
            }));
            cx.stop_propagation();
            window.refresh();
        })
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left((grab - line) / 2.0)
                .w(line)
                .when(dragging, |d| d.bg(ring))
                .when(!dragging, |d| d.group_hover(group, move |s| s.bg(strong))),
        )
}

/// While a drag is on, follows the pointer anywhere in the window until the button comes up,
/// resizing `table`'s column as it goes and telling the owner at the end.
pub(super) fn follow_pointer(
    drag: Rc<Shared<Option<Drag>>>,
    table: WeakEntity<DataTable>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            if drag.get().is_none() {
                return;
            }
            window.on_mouse_event({
                let (drag, table) = (Rc::clone(&drag), table.clone());
                move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let Some(d) = drag.get() else { return };
                    if e.pressed_button != Some(MouseButton::Left) {
                        drag.set(None);
                        window.refresh();
                        return;
                    }
                    let width = d.width + (e.position.x - d.pointer_x);
                    table
                        .update(cx, |t, cx| t.set_column_width(d.column, Some(width), cx))
                        .ok();
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if let Some(d) = drag.take() {
                    table
                        .update(cx, |t, cx| {
                            let width = t.column_width(d.column, cx);
                            t.resize(d.column, width, cx);
                        })
                        .ok();
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .size_0()
}
