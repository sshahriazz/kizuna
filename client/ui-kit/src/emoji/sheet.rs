//! A sprite sheet's geometry (docs/04 §8.8.6 "Sheets, not frames"; R1): an emoji's frames at
//! one device size in one image, in rows of cells, each cell with a 1 px gutter on every side
//! so a neighbour never bleeds in when the GPU samples it. A still is a sheet of one cell.
//!
//! GPUI's `paint_image` crops the image to the painted bounds, so a cell is drawn by placing the
//! whole sheet so that the cell lands on the emoji's box (R1: "sheets work").

use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// Empty device pixels around each cell.
pub const GUTTER: u32 = 1;

/// Where each cell of a sheet is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SheetLayout {
    /// How many cells (frames): 1 for a still.
    pub cells: u32,
    /// Cells a row.
    pub cols: u32,
    /// A cell's side in device pixels (the emoji, without its gutter).
    pub side: u32,
}

impl SheetLayout {
    /// `cells` cells of `side` device pixels, in a roughly square sheet.
    #[must_use]
    pub fn new(cells: u32, side: u32) -> Self {
        let cells = cells.max(1);
        let cols = (cells as f32).sqrt().ceil() as u32;
        Self {
            cells,
            cols: cols.max(1),
            side: side.max(1),
        }
    }

    /// A still: one cell.
    #[must_use]
    pub fn still(side: u32) -> Self {
        Self::new(1, side)
    }

    #[must_use]
    pub const fn rows(&self) -> u32 {
        self.cells.div_ceil(self.cols)
    }

    /// From one cell's corner to the next one's.
    #[must_use]
    pub const fn pitch(&self) -> u32 {
        self.side + 2 * GUTTER
    }

    /// The sheet's size in device pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.cols * self.pitch()
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.rows() * self.pitch()
    }

    /// The sheet's bytes (4 a pixel).
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.width() as usize * self.height() as usize * 4
    }

    /// The top-left device pixel of cell `cell`'s emoji (inside its gutter).
    #[must_use]
    pub const fn origin(&self, cell: u32) -> (u32, u32) {
        let cell = if cell < self.cells { cell } else { 0 };
        (
            (cell % self.cols) * self.pitch() + GUTTER,
            (cell / self.cols) * self.pitch() + GUTTER,
        )
    }

    /// Where to place the whole sheet so that cell `cell` fills `target` (the emoji's box, as
    /// drawn this frame): pass it to `paint_image` as its image bounds, with `target` as its
    /// bounds.
    #[must_use]
    pub fn image_bounds(&self, cell: u32, target: Bounds<Pixels>) -> Bounds<Pixels> {
        // Logical pixels per device pixel of this sheet, at the box's drawn size.
        let unit = target.size.width / px(self.side as f32);
        let (x, y) = self.origin(cell);
        let origin: Point<Pixels> = point(
            target.origin.x - px(x as f32) * unit,
            target.origin.y - px(y as f32) * unit,
        );
        let extent: Size<Pixels> = size(
            px(self.width() as f32) * unit,
            px(self.height() as f32) * unit,
        );
        Bounds::new(origin, extent)
    }
}

/// The device pixels of an emoji box `side` logical pixels wide at `scale` (the window's scale
/// factor).
#[must_use]
pub fn device_side(side: Pixels, scale: f32) -> u16 {
    (f32::from(side) * scale)
        .round()
        .clamp(1.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_is_roughly_square_with_a_gutter_round_each_cell() {
        let s = SheetLayout::new(70, 32);
        assert_eq!((s.cols, s.rows()), (9, 8));
        assert_eq!(s.pitch(), 34);
        assert_eq!((s.width(), s.height()), (306, 272));
        assert_eq!(s.origin(0), (1, 1));
        assert_eq!(s.origin(10), (34 + 1, 34 + 1));
        assert_eq!(s.origin(99), (1, 1), "out of range: the rest frame");
        // R1: about 305 KB a sheet at 32 px.
        assert!(s.bytes() > 300_000 && s.bytes() < 340_000, "{}", s.bytes());
        assert_eq!(SheetLayout::still(48).cells, 1);
    }

    #[test]
    fn a_cell_lands_on_its_box() {
        let s = SheetLayout::new(4, 40);
        let target = Bounds::new(point(px(100.), px(50.)), size(px(20.), px(20.)));
        let placed = s.image_bounds(3, target);
        // Cell 3 is at (1, 1) in a 2 × 2 sheet: its emoji starts 43 device px in, 21.5 logical.
        assert_eq!(placed.origin, point(px(100. - 21.5), px(50. - 21.5)));
        assert_eq!(placed.size.width, px(84. / 2.));
        assert_eq!(device_side(px(20.), 2.0), 40);
    }
}
