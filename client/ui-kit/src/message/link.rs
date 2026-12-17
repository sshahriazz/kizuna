//! A link inside a shaped text (a message body's line, a system message's sentence): the
//! text can't hold focus itself, so each link has a Tab stop of its own beside it, and
//! `ring-focus` is drawn round its words while that stop has keyboard focus (docs/04 §11.2).

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement as _, IntoElement, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TextLayout, Window, canvas, div,
    point,
};

use crate::Theme;
use crate::press::{Layers, Paint, Press};
use crate::traits::Clickable as _;

/// Link `i`'s Tab stop beside a line's text: no size, named `words`, Enter does `on_press`.
pub(super) fn link_stop(
    i: usize,
    words: SharedString,
    focus: &FocusHandle,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let stop = div()
        .id(ElementId::NamedInteger(
            SharedString::new_static("link"),
            i as u64,
        ))
        .absolute()
        .size_0()
        .role(Role::Link)
        .aria_label(words);
    let layers = Layers {
        style: Paint::CLEAR,
        value: Paint::CLEAR,
        hover: Paint::CLEAR,
        pressed: Paint::CLEAR,
        disabled: Paint::CLEAR,
    };
    Press::default()
        .focusable(focus)
        .on_click(move |_, window, cx| on_press(window, cx))
        .wire(stop, &layers, window, cx)
        .into_any_element()
}

/// `ring-focus` round the words at `range` of a shaped text, once `layout` is laid out: one
/// box per line the words are on, `space-1` clear of them across and `line-focus` above and
/// below (inside the line's leading), drawn over the text. It goes after the text, in a parent
/// that is `relative`.
pub(super) fn link_ring(layout: TextLayout, range: Range<usize>, theme: &Theme) -> AnyElement {
    let shadows = theme.shadow.ring_focus.clone();
    let across = theme.space.s1;
    let down = theme.line.focus;
    let corners = theme.radius.xs;
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let (Some(start), Some(end)) = (
                layout.position_for_index(range.start),
                layout.position_for_index(range.end),
            ) else {
                return;
            };
            let all = layout.bounds();
            let height = layout.line_height();
            let mut top = start.y;
            while top <= end.y {
                let left = if top == start.y { start.x } else { all.left() };
                let right = if top == end.y { end.x } else { all.right() };
                if right > left {
                    let words = Bounds::from_corners(point(left, top), point(right, top + height));
                    let boxed = Bounds::from_corners(
                        point(words.left() - across, words.top() - down),
                        point(words.right() + across, words.bottom() + down),
                    );
                    window.paint_inset_shadows(boxed, corners.into(), &shadows);
                }
                top += height;
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
