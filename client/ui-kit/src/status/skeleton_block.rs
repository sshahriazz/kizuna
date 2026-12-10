//! One skeleton block (docs/04 §9.8 *Skeleton*, §7.3 row 62): a monochrome SVG rectangle sized
//! by layout, in `bg-control`, with `radius-xs` corners (`corner-avatar` where it stands for an
//! avatar, a picture's own where it stands for a picture, K22), pulsing on the GPU
//! ([`loops::skeleton_pulse`]).
//!
//! GPUI rasterises an SVG at the width it is laid out at and keeps the SVG's own aspect ratio,
//! so a rectangle of any size needs SVG data of that size. The block measures itself as laid
//! out (a canvas, in prepaint), keeps the size beside it, and draws its rectangle at that size
//! from the next frame on; a new size (a resize) asks for one more frame. The first frame
//! draws nothing, which no one sees: a skeleton shows only after `delay-pending` anyway, and
//! an avatar's picture block (shown at once) comes one frame after its box.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Div, ElementId, ParentElement as _, Pixels, Size, Styled as _, Window, canvas, div, svg,
};

use crate::ActiveTheme as _;
use crate::motion::loops;

/// A block's corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Corners {
    /// A bar: `radius-xs`.
    Bar,
    /// An avatar: `corner-avatar` for its size.
    Avatar,
    /// A picture's own corners, each its own radius (a grid's tile rounds its outer one only).
    Picture(gpui::Corners<Pixels>),
}

/// A block keyed `id` (unique within the skeleton), sized by its caller.
pub(crate) fn block(id: ElementId, corners: Corners, window: &mut Window, cx: &mut App) -> Div {
    let measured = window
        .use_keyed_state(id, cx, |_, _| Rc::new(Cell::new(None::<Size<Pixels>>)))
        .read(cx)
        .clone();
    let shape = match measured.get() {
        Some(size) => {
            let theme = Arc::clone(cx.theme());
            let radii = match corners {
                Corners::Bar => gpui::Corners::all(theme.radius.xs),
                Corners::Avatar => gpui::Corners::all(theme.corner.avatar.radius(size.height)),
                Corners::Picture(radii) => radii,
            };
            let rect = svg()
                .data(&rectangle(size, radii))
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

/// A filled rectangle `size` big with corners `radii`, as SVG: a `rect` when they are all
/// alike, else a path with each corner its own arc.
fn rectangle(size: Size<Pixels>, radii: gpui::Corners<Pixels>) -> Vec<u8> {
    let (w, h) = (size.width.as_f32(), size.height.as_f32());
    let cap = |radius: Pixels| radius.as_f32().min(w / 2.0).min(h / 2.0);
    let [tl, tr, br, bl] = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ]
    .map(cap);
    let shape = if tl == tr && tr == br && br == bl {
        format!("<rect width=\"{w}\" height=\"{h}\" rx=\"{tl}\" ry=\"{tl}\"/>")
    } else {
        format!(
            "<path d=\"M{tl} 0H{x1}A{tr} {tr} 0 0 1 {w} {tr}V{y1}A{br} {br} 0 0 1 {x2} {h}H{bl}\
             A{bl} {bl} 0 0 1 0 {y2}V{tl}A{tl} {tl} 0 0 1 {tl} 0Z\"/>",
            x1 = w - tr,
            y1 = h - br,
            x2 = w - br,
            y2 = h - bl,
        )
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\">{shape}</svg>"
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use gpui::{px, size};

    use super::*;

    #[test]
    fn a_block_is_a_rectangle_its_own_size_with_its_corners_capped() {
        let all = |r: f32| gpui::Corners::all(px(r));
        let svg = String::from_utf8(rectangle(size(px(120.0), px(14.0)), all(4.0))).unwrap();
        assert!(svg.contains("viewBox=\"0 0 120 14\""), "{svg}");
        assert!(svg.contains("rx=\"4\""), "{svg}");
        let pill = String::from_utf8(rectangle(size(px(10.0), px(6.0)), all(8.0))).unwrap();
        assert!(
            pill.contains("rx=\"3\""),
            "a radius is at most half the short side: {pill}"
        );
    }

    #[test]
    fn a_block_whose_corners_differ_is_a_path_with_each_corner_its_own() {
        let tile = gpui::Corners {
            top_left: px(8.0),
            ..gpui::Corners::all(Pixels::ZERO)
        };
        let svg = String::from_utf8(rectangle(size(px(100.0), px(50.0)), tile)).unwrap();
        assert!(
            svg.contains("<path d=\"M8 0H100A0 0 0 0 1 100 0V50"),
            "{svg}"
        );
        assert!(svg.contains("V8A8 8 0 0 1 8 0Z\""), "{svg}");
    }
}
