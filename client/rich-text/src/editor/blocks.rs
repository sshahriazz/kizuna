//! Whole-block commands (slice 1.5): turn into, move up or down, duplicate,
//! delete; and the link under the caret for the link dialog.
//!
//! The selected blocks are every line the selection touches.

use std::ops::Range;

use super::{Editor, Selection};
use crate::fragment::Line;
use crate::schema::Block;

impl Editor {
    /// Index range of the lines the selection touches.
    fn selected_lines(&self) -> Range<usize> {
        let r = self.sel.range();
        self.doc.line_at(r.start)..self.doc.line_at(r.end) + 1
    }

    /// Sets every selected line to `block` (unlike [`Self::toggle_block`],
    /// never toggles back to a paragraph).
    pub fn turn_into(&mut self, block: &Block) {
        if !self.config.rich {
            return;
        }
        let range = self.sel.range();
        self.edit(|e| e.doc.set_block(range, block));
    }

    /// Moves the selected blocks one line up or down, keeping the selection
    /// on them. Returns `false` at the edge of the document.
    pub fn move_blocks(&mut self, down: bool) -> bool {
        let lines = self.selected_lines();
        if down {
            self.move_blocks_to(lines.end + 1)
        } else {
            lines.start > 0 && self.move_blocks_to(lines.start - 1)
        }
    }

    /// Moves the selected blocks so they sit before line `target` (by index,
    /// counted before the move; the line count puts them last), keeping the
    /// selection on them, as one undo step. Returns `false` if they would
    /// not move. Dragging a block handle ends here.
    pub fn move_blocks_to(&mut self, target: usize) -> bool {
        let lines = self.selected_lines();
        let count = self.doc.lines().len();
        if !self.config.multiline || target > count || (lines.start..=lines.end).contains(&target) {
            return false;
        }
        let sel = self.sel;
        let (range, region, sel) = if target < lines.start {
            // The lines in between drop below the blocks.
            let mut region = self.region(lines.clone());
            region.extend(self.region(target..lines.start));
            let shift: usize = (target..lines.start).map(|i| self.line_len(i)).sum();
            let sel = Selection {
                anchor: sel.anchor - shift,
                head: sel.head - shift,
            };
            (target..lines.end, region, sel)
        } else {
            let mut region = self.region(lines.end..target);
            region.extend(self.region(lines.clone()));
            let shift: usize = (lines.end..target).map(|i| self.line_len(i)).sum();
            let sel = Selection {
                anchor: sel.anchor + shift,
                head: sel.head + shift,
            };
            (lines.start..target, region, sel)
        };
        self.replace_lines(range, &region, sel);
        true
    }

    /// Copies the selected blocks right below themselves; the selection
    /// moves to the copy.
    pub fn duplicate_blocks(&mut self) {
        if !self.config.multiline {
            return;
        }
        let lines = self.selected_lines();
        let mut region = self.region(lines.clone());
        let length: usize = lines.clone().map(|l| self.line_len(l)).sum();
        region.extend(region.clone());
        let sel = Selection {
            anchor: self.sel.anchor + length,
            head: self.sel.head + length,
        };
        self.replace_lines(lines, &region, sel);
    }

    /// Deletes the selected blocks entirely; the caret goes to the start of
    /// the block that takes their place.
    pub fn delete_blocks(&mut self) {
        let lines = self.selected_lines();
        let doc_lines = self.doc.lines();
        let start = doc_lines[lines.start].range.start;
        let end = doc_lines[lines.end - 1].range.end;
        let last_in_doc = lines.end == doc_lines.len();
        // A join keeps the first line's type, so remember the survivor's own.
        let next = doc_lines.get(lines.end).map(|l| l.block.clone());
        self.edit(|e| {
            if let (false, Some(next)) = (last_in_doc, next) {
                // Remove the lines with their line breaks.
                e.doc.delete(start..end + 1);
                e.doc.set_block(start..start, &next);
                e.sel = Selection::caret(start);
            } else if start > 0 {
                // Last lines: remove the break before them instead.
                let prev_block = e.doc.lines()[lines.start - 1].block.clone();
                e.doc.delete(start - 1..end);
                e.doc.set_block(start - 1..start - 1, &prev_block);
                let line = &e.doc.lines()[e.doc.line_at(start - 1)];
                e.sel = Selection::caret(line.range.start);
            } else {
                // The whole document: one empty paragraph remains.
                e.doc.delete(0..end);
                e.doc.set_block(0..0, &Block::Paragraph);
                e.sel = Selection::caret(0);
            }
        });
    }

    /// The link under the caret (or around the selection): its range and URL.
    #[must_use]
    pub fn link_at_selection(&self) -> Option<(Range<usize>, String)> {
        let pos = self.sel.range().start;
        let line = &self.doc.lines()[self.doc.line_at(pos)];
        let i = line.spans.iter().position(|s| {
            s.marks.link.is_some() && s.range.start <= pos && pos < s.range.end
                || s.marks.link.is_some() && s.range.end == pos && !self.sel.is_empty()
        })?;
        let url = line.spans[i].marks.link.clone()?;
        let same = |s: &crate::doc::Span| s.marks.link.as_deref() == Some(url.as_str());
        let mut start = i;
        while start > 0 && same(&line.spans[start - 1]) {
            start -= 1;
        }
        let mut end = i;
        while end + 1 < line.spans.len() && same(&line.spans[end + 1]) {
            end += 1;
        }
        Some((
            line.spans[start].range.start..line.spans[end].range.end,
            url,
        ))
    }

    /// Bytes of line `i` including its line break.
    fn line_len(&self, i: usize) -> usize {
        let r = &self.doc.lines()[i].range;
        r.end + 1 - r.start
    }

    /// Lines `range` (by index) as fragment lines, empty ones included.
    fn region(&self, range: Range<usize>) -> Vec<Line> {
        let lines = self.doc.lines();
        range
            .map(|i| {
                let r = &lines[i].range;
                self.doc
                    .fragment(r.start..r.end + 1)
                    .lines
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| Line::new(lines[i].block.clone()))
            })
            .collect()
    }

    /// Replaces lines `range` (by index) with `new` as one undo step and
    /// sets the selection. Each line keeps exactly its own block type.
    fn replace_lines(&mut self, range: Range<usize>, new: &[Line], sel: Selection) {
        let lines = self.doc.lines();
        let start = lines[range.start].range.start;
        let end = lines[range.end - 1].range.end;
        let first = range.start;
        self.edit(|e| {
            e.doc.delete(start..end);
            let mut at = start;
            for (i, line) in new.iter().enumerate() {
                if i > 0 {
                    e.doc.split_line(at);
                    at += 1;
                }
                for inline in &line.inlines {
                    match inline {
                        crate::Inline::Text { text, marks } => {
                            e.doc.insert_text(at, text, marks);
                            at += text.len();
                        }
                        crate::Inline::Mention(m) => {
                            e.doc.insert_mention(at, m);
                            at += crate::OBJECT.len_utf8();
                        }
                    }
                }
            }
            for (i, line) in new.iter().enumerate() {
                let pos = e.doc.lines()[first + i].range.start;
                e.doc.set_block(pos..pos, &line.block);
            }
            e.sel = sel;
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{rich, typed};
    use crate::schema::{Block, Mark};

    fn three() -> crate::Editor {
        let mut e = rich("- a");
        e.newline();
        typed(&mut e, "b");
        e.toggle_block(&Block::bullet());
        e.newline();
        typed(&mut e, "> c");
        e
    }

    #[test]
    fn blocks_move_up_and_down_with_their_type_and_formatting() {
        let mut e = three();
        assert_eq!(e.debug_text(), "- a\nb\n> c\n");
        // Caret on "c": move it up twice, then try past the top.
        assert!(e.move_blocks(false));
        assert_eq!(e.debug_text(), "- a\n> c\nb\n");
        assert!(e.move_blocks(false));
        assert_eq!(e.debug_text(), "> c\n- a\nb\n");
        assert!(!e.move_blocks(false));
        typed(&mut e, "!");
        assert_eq!(
            e.debug_text(),
            "> c!\n- a\nb\n",
            "the caret stayed on the block"
        );
        assert!(e.undo());
        assert!(e.undo());
        assert_eq!(
            e.debug_text(),
            "- a\n> c\nb\n",
            "each move is one undo step"
        );
        // Two selected lines move together, bold kept.
        let mut e = rich("one");
        e.newline();
        typed(&mut e, "two");
        e.newline();
        typed(&mut e, "three");
        e.select(0, 3);
        e.toggle_mark(Mark::Bold);
        e.select(0, 5);
        assert!(e.move_blocks(true));
        assert_eq!(e.debug_text(), "three\n**one**\ntwo\n");
        assert!(!e.move_blocks(true));
        // A handle drag: "three" goes last in one undo step.
        e.move_to(0, false);
        assert!(!e.move_blocks_to(0) && !e.move_blocks_to(1), "onto itself");
        assert!(e.move_blocks_to(3));
        assert_eq!(e.debug_text(), "**one**\ntwo\nthree\n");
        typed(&mut e, "!");
        assert_eq!(e.debug_text(), "**one**\ntwo\n!three\n");
        assert!(e.undo());
        assert!(e.undo());
        assert_eq!(e.debug_text(), "three\n**one**\ntwo\n");
    }

    #[test]
    fn duplicate_and_delete_whole_blocks() {
        let mut e = three();
        e.duplicate_blocks();
        assert_eq!(e.debug_text(), "- a\nb\n> c\n> c\n");
        e.delete_blocks();
        assert_eq!(e.debug_text(), "- a\nb\n> c\n");
        e.move_to(0, false);
        e.delete_blocks();
        assert_eq!(e.debug_text(), "b\n> c\n");
        e.select_all();
        e.delete_blocks();
        assert_eq!(e.debug_text(), "\n");
    }

    #[test]
    fn turn_into_sets_and_link_at_finds_the_whole_link() {
        let mut e = rich("see the docs");
        e.select(8, 12);
        e.set_link(Some("https://kizuna.app"));
        e.move_to(10, false);
        let (range, url) = e.link_at_selection().expect("link");
        assert_eq!((range, url.as_str()), (8..12, "https://kizuna.app"));
        e.move_to(2, false);
        assert!(e.link_at_selection().is_none());
        e.turn_into(&Block::Quote);
        e.turn_into(&Block::Quote);
        assert_eq!(e.debug_text(), "> see the docs\n");
    }
}
