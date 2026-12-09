//! Shaping and geometry: each block is shaped on its own, wrapped to the width left after its
//! inset (so lists, quotes and code blocks keep their shape), and the laid-out text answers
//! where an offset is drawn, which offset is under a point, and what a selection covers.

use std::ops::Range;

use gpui::{Bounds, Pixels, Point, ShapedLine, WrappedLine, point, px, size};
use kizuna_rich_text::Block;

use super::display_map::DisplayMap;
use super::sources::Source;
use crate::Theme;

/// The text's size and whether it wraps.
#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub font_size: Pixels,
    /// The `code` role's size, for code blocks; they keep the field's line height (docs/04
    /// §3.2). Inline code stays at `font_size`: GPUI 0.3.16 shapes a line at one size (a
    /// `TextRun` has no size of its own).
    pub code_size: Pixels,
    pub line_height: Pixels,
    pub wrap: bool,
}

/// The editor's lengths, read from the theme when it lays out (docs/04 §9.3).
#[derive(Clone, Copy)]
pub(super) struct Lengths {
    /// A list level's gutter (`space-6`).
    pub list_step: Pixels,
    /// A quote's text inset (`space-3-5`); its bar sits in it.
    pub quote: Pixels,
    /// A code block's inset at either side (`space-3`).
    pub code: Pixels,
    /// The gap between a list marker and its text (`space-1-5`).
    pub marker_gap: Pixels,
    /// The width shown for a selected line break (`space-1-5`).
    pub newline: Pixels,
    /// The caret (`line-caret`); also the narrowest a selection or IME box is drawn.
    pub caret: Pixels,
}

impl Lengths {
    pub fn of(theme: &Theme) -> Self {
        Self {
            list_step: theme.space.s6,
            quote: theme.space.s3_5,
            code: theme.space.s3,
            marker_gap: theme.space.s1_5,
            newline: theme.space.s1_5,
            caret: theme.line.caret,
        }
    }

    /// How far a block's text sits from the text area's left edge.
    pub fn inset(&self, block: &Block) -> Pixels {
        match block {
            Block::Paragraph => px(0.0),
            Block::List { indent, .. } => self.list_step * f32::from(indent + 1),
            Block::Quote => self.quote,
            Block::Code { .. } => self.code,
        }
    }
}

/// One block as laid out (positions relative to the editor's text origin).
pub(super) struct LaidLine {
    pub doc: Range<usize>,
    pub block: Block,
    pub top: Pixels,
    pub left: Pixels,
    pub wrapped: WrappedLine,
    pub map: DisplayMap,
    /// Display offsets where each visual row starts (`[0, …]`).
    pub rows: Vec<usize>,
    pub marker: Option<ShapedLine>,
}

impl LaidLine {
    pub fn x(&self, disp: usize) -> Pixels {
        self.wrapped.unwrapped_layout.x_for_index(disp)
    }

    fn row_start(&self, row: usize) -> usize {
        self.rows.get(row).copied().unwrap_or_default()
    }

    /// The row `disp` is drawn on. At a wrap point the caret belongs to the end of the
    /// earlier row, a selection start to the next row.
    pub fn row_of(&self, disp: usize, start_of_next: bool) -> usize {
        if start_of_next {
            self.rows.iter().rposition(|&s| s <= disp).unwrap_or(0)
        } else {
            self.rows
                .iter()
                .filter(|&&s| s < disp)
                .count()
                .saturating_sub(1)
        }
    }

    pub fn row_end(&self, row: usize) -> usize {
        self.rows
            .get(row + 1)
            .copied()
            .unwrap_or(self.wrapped.len())
    }

    /// `disp` as a point (top of its row), relative to the line's text.
    fn point(&self, disp: usize, row: usize, line_height: Pixels) -> Point<Pixels> {
        point(
            self.x(disp) - self.x(self.row_start(row)),
            line_height * row as f32,
        )
    }

    pub fn height(&self, line_height: Pixels) -> Pixels {
        line_height * self.rows.len() as f32
    }
}

/// The whole text as laid out, and where it was drawn last.
pub(super) struct Laid {
    pub width: Pixels,
    pub height: Pixels,
    pub line_height: Pixels,
    pub lengths: Lengths,
    pub lines: Vec<LaidLine>,
    /// Window position of the editor's text area (set at prepaint).
    pub origin: Point<Pixels>,
    /// Horizontal scroll of a single-line field.
    pub scroll_x: Pixels,
    /// Vertical scroll of a field taller than its maximum height.
    pub scroll_y: Pixels,
    /// Height of the field's text area (less than `height` when it scrolls).
    pub visible_height: Pixels,
}

/// Shapes every block at `width`.
pub(super) fn shape(
    sources: &[Source],
    width: Pixels,
    m: Metrics,
    lengths: Lengths,
    window: &gpui::Window,
) -> Laid {
    let mut top = px(0.0);
    let mut lines = Vec::with_capacity(sources.len());
    for s in sources {
        let left = lengths.inset(&s.block);
        let size = if s.block.is_code() {
            m.code_size
        } else {
            m.font_size
        };
        let wrap_width = m.wrap.then(|| {
            let right = if s.block.is_code() {
                lengths.code
            } else {
                px(0.0)
            };
            // Never narrower than one list step, so a narrow field still wraps words.
            (width - left - right).max(lengths.list_step)
        });
        let wrapped = window
            .text_system()
            .shape_text(s.text.clone(), size, &s.runs, wrap_width, None)
            .ok()
            .and_then(|lines| lines.into_iter().next())
            .unwrap_or_default();
        let mut rows = vec![0];
        for boundary in wrapped.wrap_boundaries() {
            // GPUI 0.3.16 keeps a run's glyphs in `ShapedGlyphs`, which derefs to a slice.
            let glyph = wrapped
                .runs()
                .get(boundary.run_ix)
                .and_then(|run| run.glyphs.get(boundary.glyph_ix));
            if let Some(glyph) = glyph {
                rows.push(glyph.index);
            }
        }
        let marker = s.marker.as_ref().map(|(text, run)| {
            window.text_system().shape_line(
                text.clone(),
                m.font_size,
                std::slice::from_ref(run),
                None,
            )
        });
        let line = LaidLine {
            doc: s.doc.clone(),
            block: s.block.clone(),
            top,
            left,
            wrapped,
            map: s.map.clone(),
            rows,
            marker,
        };
        top += line.height(m.line_height);
        lines.push(line);
    }
    Laid {
        width,
        height: top.max(m.line_height),
        line_height: m.line_height,
        lengths,
        lines,
        origin: Point::default(),
        scroll_x: px(0.0),
        scroll_y: px(0.0),
        visible_height: px(0.0),
    }
}

impl Laid {
    pub fn line_of(&self, doc: usize) -> Option<&LaidLine> {
        self.lines
            .iter()
            .find(|l| l.doc.start <= doc && doc <= l.doc.end)
    }

    /// The caret position for document offset `doc` (top of its row, relative to the
    /// editor's text origin).
    pub fn point_for(&self, doc: usize) -> Option<Point<Pixels>> {
        let line = self.line_of(doc)?;
        Some(self.point_for_display(line, line.map.to_display(doc)))
    }

    pub fn point_for_display(&self, line: &LaidLine, disp: usize) -> Point<Pixels> {
        let row = line.row_of(disp, false);
        let p = line.point(disp, row, self.line_height);
        point(line.left + p.x, line.top + p.y)
    }

    /// The document offset nearest to `p` (relative to the text origin).
    pub fn index_for(&self, p: Point<Pixels>) -> usize {
        let Some(line) = self
            .lines
            .iter()
            .rev()
            .find(|l| l.top <= p.y)
            .or_else(|| self.lines.first())
        else {
            return 0;
        };
        let lh = self.line_height;
        // Within the line: below its last row counts as its last row.
        let y = (p.y - line.top).clamp(px(0.0), line.height(lh) - lh / 2.0);
        let x = (p.x - line.left).max(px(0.0));
        let disp = line
            .wrapped
            .closest_index_for_position(point(x, y), lh)
            .unwrap_or_else(|i| i);
        line.map.to_doc(disp)
    }

    /// Start (or end) of the visual row holding `doc`.
    pub fn row_edge(&self, doc: usize, end: bool) -> Option<usize> {
        let line = self.line_of(doc)?;
        let row = line.row_of(line.map.to_display(doc), false);
        let disp = if end {
            line.row_end(row)
        } else {
            line.row_start(row)
        };
        Some(line.map.to_doc(disp))
    }

    /// Rectangles covering `range` (relative to the text origin). A selected line break
    /// shows as a little extra width at the end of its line.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let lh = self.line_height;
        let mut rects = Vec::new();
        if range.is_empty() {
            return rects;
        }
        for line in &self.lines {
            if range.end < line.doc.start || range.start > line.doc.end {
                continue;
            }
            let a = range.start.max(line.doc.start);
            let b = range.end.min(line.doc.end);
            let newline = if range.end > line.doc.end {
                self.lengths.newline
            } else {
                px(0.0)
            };
            if a == b && newline == px(0.0) {
                continue;
            }
            let (da, db) = (line.map.to_display(a), line.map.to_display(b));
            let ra = line.row_of(da, true);
            let rb = line.row_of(db, false).max(ra);
            for row in ra..=rb {
                let row_start = line.x(line.row_start(row));
                let x0 = if row == ra {
                    line.x(da) - row_start
                } else {
                    px(0.0)
                };
                let x1 = if row == rb {
                    line.x(db) - row_start + newline
                } else {
                    line.x(line.row_end(row)) - row_start
                };
                rects.push(Bounds::new(
                    point(line.left + x0, line.top + lh * row as f32),
                    size((x1 - x0).max(self.lengths.caret), lh),
                ));
            }
        }
        rects
    }
}
