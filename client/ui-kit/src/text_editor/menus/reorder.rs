//! Moving blocks by dragging their handle (docs/04 §7.3 rows 64, 66, 67; §10.2 *Dragging* and
//! *Dropped*; §9.3 *Block handle*). The pointer and the handle are [`super::handle`]'s; this is
//! what the drag draws.
//!
//! - **Pick up** (row 64): once the press has moved past the gutter's inset, the blocks in place
//!   become a placeholder at once (`bg-control` in their shape, their text hidden) and a
//!   preview of them follows the pointer directly: drawn on `bg-overlay` with a `border-subtle`
//!   edge at level 4 (`shadow-4`), no scale, over everything (GPUI draws it last).
//! - **Where they land**: a `line-selected` drop line in `accent-solid` at the line they would
//!   sit before. Editor blocks open no gap (§10.2: the gap is for lists), so nothing else moves.
//! - **Drop** (row 66): the preview goes and the blocks are in their new place at once; the drop
//!   tint, `accent-subtle`, settles from their rows back to the field over `duration-settle`
//!   with `ease-settle`. Blocks dropped where they were don't move and show no tint.
//! - **Cancel** (row 67; Esc, or letting go outside the field): the preview and the drop line go
//!   at once and the blocks are back as they were.
//!
//! Under reduce motion there is no tint (row 66); the rest never animated.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Styled as _, Window, anchored, canvas, deferred, div,
};
use kizuna_rich_text::Block;

use crate::motion::{Tint, TintKind};
use crate::overlay::TOOLTIPS;
use crate::text_editor::TextEditor;
use crate::text_editor::layout::Laid;
use crate::text_editor::paint;
use crate::theme::Elevation;
use crate::{ActiveTheme as _, Theme};

/// A block handle being pressed or dragged.
#[derive(Clone, Copy, Debug)]
pub(in crate::text_editor) struct BlockDrag {
    /// The line whose handle was pressed.
    pub line: usize,
    /// Where the press was (window y).
    pub start_y: Pixels,
    /// It has moved far enough to be a drag (not a click), and the blocks are picked up.
    pub moved: bool,
    /// The line the blocks would land before.
    pub target: usize,
    /// The blocks picked up: lines `first..end`.
    pub first: usize,
    pub end: usize,
    /// Where the pointer is (window coordinates).
    pub pointer: Point<Pixels>,
    /// The pointer's offset from the blocks' top-left corner when they were picked up.
    pub grab: Point<Pixels>,
}

impl BlockDrag {
    pub fn new(line: usize, at: Point<Pixels>) -> Self {
        Self {
            line,
            start_y: at.y,
            moved: false,
            target: line,
            first: line,
            end: line + 1,
            pointer: at,
            grab: Point::default(),
        }
    }
}

/// What the editor draws of a drag: the picked-up blocks hidden, a placeholder in their place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::text_editor) struct Reorder {
    pub lines: Range<usize>,
}

impl Reorder {
    /// The placeholder's left edge, top and height (the text's coordinates): the blocks' own.
    pub fn place(&self, laid: &Laid) -> (Pixels, Pixels, Pixels) {
        let left = laid
            .lines
            .get(self.lines.clone())
            .map_or(Pixels::ZERO, |ls| {
                ls.iter().map(|l| l.left).fold(laid.width, Pixels::min)
            });
        let first = top(laid, self.lines.start);
        (left, first, top(laid, self.lines.end) - first)
    }

    /// The radius of the blocks' shape: a code block's plate, otherwise square (text has no
    /// corners of its own).
    pub fn radius(&self, laid: &Laid, theme: &Theme) -> Pixels {
        block_radius(laid, self.lines.clone(), theme)
    }
}

/// The blocks just dropped, and their tint settling (row 66).
#[derive(Clone)]
pub(in crate::text_editor) struct Dropped {
    pub lines: Range<usize>,
    pub tint: Tint,
}

/// Line `i`'s top (the text's coordinates); past the last line, the text's bottom.
pub(super) fn top(laid: &Laid, i: usize) -> Pixels {
    laid.lines.get(i).map_or(laid.height, |l| l.top)
}

fn block_radius(laid: &Laid, lines: Range<usize>, theme: &Theme) -> Pixels {
    let code = laid
        .lines
        .get(lines)
        .is_some_and(|ls| ls.iter().all(|l| matches!(l.block, Block::Code { .. })));
    if code {
        theme.radius.code
    } else {
        Pixels::ZERO
    }
}

impl TextEditor {
    /// The press has moved past the gutter's inset: picks up the block under the handle (or
    /// the selected blocks, when the selection covers it), leaving a placeholder in their place.
    pub(super) fn pick_up(
        &mut self,
        drag: &mut BlockDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_line_for_block(drag.line, window, cx);
        let doc = self.editor.document();
        let range = self.editor.selection().range();
        (drag.first, drag.end) = (doc.line_at(range.start), doc.line_at(range.end) + 1);
        drag.moved = true;
        if let Some(laid) = self.layout.as_ref() {
            let first = top(laid, drag.first);
            let corner = laid.origin + Point::new(Pixels::ZERO, first - laid.scroll_y);
            drag.grab = drag.pointer - corner;
        }
        self.menus.reorder = Some(Reorder {
            lines: drag.first..drag.end,
        });
    }

    /// Ends a press on a block handle, changing nothing: the preview and the drop line go at
    /// once and the blocks are where they were (row 67). Esc does this, and so does letting go
    /// outside the field; a press that hasn't moved opens no menu after it. Whether a handle
    /// was held.
    pub(super) fn cancel_block_drag(&mut self, cx: &mut Context<Self>) -> bool {
        self.menus.reorder = None;
        if self.menus.drag.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    /// Let go inside the field: the blocks move to the drop line, the drop tint plays on them
    /// when they moved.
    pub(super) fn drop_blocks(
        &mut self,
        drag: BlockDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_block_drag(cx);
        if !self.editable() {
            return;
        }
        self.select_line_for_block(drag.line, window, cx);
        let moved = self.apply(window, cx, false, |t| t.editor.move_blocks_to(drag.target));
        if moved {
            let doc = self.editor.document();
            let range = self.editor.selection().range();
            let tint = Tint::new();
            tint.play();
            self.menus.dropped = Some(Dropped {
                lines: doc.line_at(range.start)..doc.line_at(range.end) + 1,
                tint,
            });
        }
        cx.notify();
    }

    /// The picked-up blocks under the pointer (row 64): their own lines, drawn on a level-4
    /// surface over everything.
    pub(super) fn drag_preview(laid: &Rc<Laid>, drag: &BlockDrag, theme: &Theme) -> AnyElement {
        let c = &theme.colors;
        let lines = drag.first..drag.end;
        let first = top(laid, drag.first);
        let height = top(laid, drag.end) - first;
        let radius = block_radius(laid, lines.clone(), theme);
        let shown = Rc::clone(laid);
        let text = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let drawn: Vec<(usize, Pixels)> = lines
                    .clone()
                    .filter_map(|i| {
                        shown
                            .lines
                            .get(i)
                            .map(|l| (i, bounds.top() + l.top - first))
                    })
                    .collect();
                paint::fills(&shown, &drawn, bounds.left(), bounds, window, cx);
                paint::text(&shown, &drawn, bounds.left(), window, cx);
            },
        )
        .size_full();
        let surface = div()
            .debug_selector(|| "block-drag-preview".to_owned())
            .w(laid.width)
            .h(height)
            .bg(c.bg_overlay)
            .border(theme.line.edge)
            .border_color(c.border_subtle)
            .rounded(radius)
            .shadow(theme.elevation(Elevation::Modal).to_vec())
            .child(text);
        deferred(anchored().position(drag.pointer - drag.grab).child(surface))
            .with_priority(TOOLTIPS)
            .into_any_element()
    }

    /// The lines picked up and hidden while blocks are dragged (tests).
    #[must_use]
    pub fn picked_up_lines(&self) -> Option<Range<usize>> {
        self.menus.reorder.as_ref().map(|r| r.lines.clone())
    }

    /// The line the dragged blocks would land before (tests).
    #[must_use]
    pub fn drop_target(&self) -> Option<usize> {
        self.menus.drag.filter(|d| d.moved).map(|d| d.target)
    }

    /// The drop tint's strength on the blocks just dropped, 0 once it has settled (tests).
    #[must_use]
    pub fn drop_tint(&self, cx: &App) -> f32 {
        self.menus.dropped.as_ref().map_or(0.0, |d| {
            let now = cx.background_executor().now();
            let motion = cx.theme().motion;
            d.tint
                .strength_at(TintKind::Decor, &motion, now, cx.reduce_motion())
        })
    }
}
