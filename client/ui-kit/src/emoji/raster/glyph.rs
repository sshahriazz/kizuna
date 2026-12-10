//! A still from `Noto-COLRv1.ttf`: one glyph, drawn by id (the asset build resolved every
//! sequence to its glyph, ligatures included, so nothing is shaped at run time), centred in a
//! square cell. Every emoji glyph of the font is one advance wide (1275 units at 1024 to the
//! em, ascender 950, descender −250), so the advance is the box: the glyph's 1200 units of
//! height sit in the middle of it.

use vello_cpu::peniko::FontData;
use vello_cpu::{Glyph, Pixmap, RenderContext, Resources};

use super::lottie::pixels;
use crate::emoji::catalog::FontBox;
use crate::emoji::sheet::{GUTTER, SheetLayout};
use crate::emoji::source::Drawn;

/// Where a glyph goes in a `side`-pixel cell: its font size (pixels to the em) and its
/// baseline below the cell's top.
fn placement(metrics: FontBox, side: u32) -> (f32, f32) {
    let unit = side as f32 / f32::from(metrics.advance);
    let size = unit * f32::from(metrics.units_per_em);
    let height = f32::from(metrics.ascender) - f32::from(metrics.descender);
    let room = (f32::from(metrics.advance) - height) * unit / 2.0;
    (size, room + f32::from(metrics.ascender) * unit)
}

/// `glyph` of `font` drawn `side` device pixels square.
pub(crate) fn still(font: &FontData, glyph: u32, metrics: FontBox, side: u32) -> Option<Drawn> {
    let layout = SheetLayout::still(side);
    let (w, h) = (
        u16::try_from(layout.width()).ok()?,
        u16::try_from(layout.height()).ok()?,
    );
    let (size, baseline) = placement(metrics, side);
    let mut ctx = RenderContext::new(w, h);
    let mut resources = Resources::new();
    let at = Glyph {
        id: glyph,
        x: GUTTER as f32,
        y: GUTTER as f32 + baseline,
    };
    ctx.glyph_run(&mut resources, font)
        .font_size(size)
        .hint(false)
        .fill_glyphs(std::iter::once(at))
        .map_err(|e| log::warn!("emoji: glyph {glyph} didn't draw: {e:?}"))
        .ok()?;
    ctx.flush();
    let mut pixmap = Pixmap::new(w, h);
    ctx.render(&mut pixmap, &mut resources);
    Some(Drawn {
        layout,
        rgba: pixels(pixmap),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_fills_the_cell_centred() {
        let noto = FontBox {
            units_per_em: 1024,
            ascender: 950,
            descender: -250,
            advance: 1275,
        };
        let (size, baseline) = placement(noto, 1275);
        assert!((size - 1024.0).abs() < 1e-3);
        assert!((baseline - (37.5 + 950.0)).abs() < 1e-3, "{baseline}");
    }
}
