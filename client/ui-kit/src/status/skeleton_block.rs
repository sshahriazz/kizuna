//! One skeleton block (docs/04 §9.8 *Skeleton*, §7.3 row 62): a monochrome SVG rectangle sized
//! by layout, in `bg-control`, with `radius-xs` corners (`corner-avatar` where it stands for an
//! avatar), pulsing on the GPU ([`loops::skeleton_pulse`]).
//!
//! GPUI rasterises an SVG at the width it is laid out at and keeps the SVG's own aspect ratio,
//! so a rectangle of any size needs SVG data of that size. The block measures itself as laid
//! out (a canvas, in prepaint), keeps the size beside it, and draws its rectangle at that size
//! from the next frame on; a new size (a resize) asks for one more frame. The first frame
//! draws nothing, which no one sees: a skeleton shows only after `delay-pending` anyway.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Div, ElementId, ParentElement as _, Pixels, Size, Styled as _, Window, canvas, div, svg,
};

use crate::ActiveTheme as _;
use crate::motion::loops;

/// A block's corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Corners {
    /// A bar: `radius-xs`.
    Bar,
    /// An avatar: `corner-avatar` for its size.
    Avatar,
}

/// A block keyed `id` (unique within the skeleton), sized by its caller.
pub(super) fn block(id: ElementId, corners: Corners, window: &mut Window, cx: &mut App) -> Div {
    let measured = window
        .use_keyed_state(id, cx, |_, _| Rc::new(Cell::new(None::<Size<Pixels>>)))
        .read(cx)
        .clone();
    let shape = match measured.get() {
        Some(size) => {
            let theme = Arc::clone(cx.theme());
            let radius = match corners {
                Corners::Bar => theme.radius.xs,
                Corners::Avatar => theme.corner.avatar.radius(size.height),
            };
            let rect = svg()
                .data(&rectangle(size, radius))
                .size_full()
                .text_color(theme.colors.bg_control);
            Some(loops::skeleton_pulse(rect, cx))
        }
        None => None,
    };
    let measure = canvas(
        move |bounds, window, _| {
            let size = bounds.size.map(|side| side.round());
            let drawable = size.width > Pixels::ZERO && size.height > Pixels::ZERO;
            let size = drawable.then_some(size);
            if measured.get() != size {
                measured.set(size);
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div().relative().children(shape).child(measure)
}

/// A filled rectangle `size` big with corners `radius`, as SVG.
fn rectangle(size: Size<Pixels>, radius: Pixels) -> Vec<u8> {
    let (w, h) = (size.width.as_f32(), size.height.as_f32());
    let r = radius.as_f32().min(w / 2.0).min(h / 2.0);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" rx=\"{r}\" ry=\"{r}\"/></svg>"
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use gpui::{px, size};

    use super::*;

    #[test]
    fn a_block_is_a_rectangle_its_own_size_with_its_corners_capped() {
        let svg = String::from_utf8(rectangle(size(px(120.0), px(14.0)), px(4.0))).unwrap();
        assert!(svg.contains("viewBox=\"0 0 120 14\""), "{svg}");
        assert!(svg.contains("rx=\"4\""), "{svg}");
        let pill = String::from_utf8(rectangle(size(px(10.0), px(6.0)), px(8.0))).unwrap();
        assert!(
            pill.contains("rx=\"3\""),
            "a radius is at most half the short side: {pill}"
        );
    }
}
