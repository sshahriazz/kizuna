//! Painting laid-out lines where they are drawn: the editor's element draws every line in
//! place (or shifted while blocks are dragged, K8b), and a drag's preview draws the picked-up
//! blocks on its own surface. Each line comes with the window y of its top.

use gpui::{App, Bounds, Pixels, TextAlign, Window, fill, point, size};
use kizuna_rich_text::Block;

use super::layout::Laid;
use crate::ActiveTheme as _;

/// The fills behind the blocks of `drawn` (line index, window top), in order: one `code-bg`
/// plate (`radius-code`) across `bounds`' width per run of touching code lines, and a
/// `line-quote` bar in `border-strong` at `x` (the text's left) beside each quote line.
pub(super) fn fills(
    laid: &Laid,
    drawn: &[(usize, Pixels)],
    x: Pixels,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &App,
) {
    let theme = cx.theme();
    let lh = laid.line_height;
    let mut code: Option<(Pixels, Pixels)> = None;
    let plate = |top: Pixels, bottom: Pixels, window: &mut Window| {
        let rect = Bounds::new(
            point(bounds.left(), top),
            size(bounds.size.width, bottom - top),
        );
        window.paint_quad(fill(rect, theme.colors.code_bg).corner_radii(theme.radius.code));
    };
    for &(i, top) in drawn {
        let Some(line) = laid.lines.get(i) else {
            continue;
        };
        let bottom = top + line.height(lh);
        match &line.block {
            Block::Code { .. } => {
                code = match code {
                    // A gap opened between two code lines splits their plate.
                    Some((start, end)) if end == top => Some((start, bottom)),
                    Some((start, end)) => {
                        plate(start, end, window);
                        Some((top, bottom))
                    }
                    None => Some((top, bottom)),
                };
            }
            other => {
                if let Some((start, end)) = code.take() {
                    plate(start, end, window);
                }
                if *other == Block::Quote {
                    let bar = Bounds::new(point(x, top), size(theme.line.quote, bottom - top));
                    window.paint_quad(fill(bar, theme.colors.border_strong));
                }
            }
        }
    }
    if let Some((start, end)) = code {
        plate(start, end, window);
    }
}

/// The text of `drawn` (line index, window top) from `x` (the text's left): each list marker in
/// its gutter, the runs' backgrounds, then the glyphs.
pub(super) fn text(
    laid: &Laid,
    drawn: &[(usize, Pixels)],
    x: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let lh = laid.line_height;
    for &(i, top) in drawn {
        let Some(line) = laid.lines.get(i) else {
            continue;
        };
        let o = point(x + line.left, top);
        if let Some(marker) = &line.marker {
            let at = o.x - marker.width() - laid.lengths.marker_gap;
            let _ = marker.paint(point(at, o.y), lh, TextAlign::Left, None, window, cx);
        }
        let _ = line
            .wrapped
            .paint_background(o, lh, TextAlign::Left, None, window, cx);
        let _ = line.wrapped.paint(o, lh, TextAlign::Left, None, window, cx);
    }
}
