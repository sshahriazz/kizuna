//! Editing: a [`Document`] plus selection, typing, deletion, movement, block
//! and mark commands, paste, IME composition, Notion-style input rules and
//! undo/redo (Loro's undo manager, restoring the selection).
//!
//! Positions are UTF-8 byte offsets. Movement and deletion respect grapheme
//! clusters (an emoji with modifiers, a letter with combining accents, a
//! mention chip are one step), so the caret never lands inside one.

use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use loro::cursor::{Cursor, Side};
use loro::{UndoItemMeta, UndoManager};
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::doc::Document;
use crate::fragment::{Fragment, Inline, Line};
use crate::schema::{Block, ListKind, MAX_INDENT, Mark, Marks, Mention, OBJECT};

mod blocks;
mod triggers;

pub use triggers::{EMOJI_MIN, MAX_QUERY, Trigger, TriggerKind};

/// What a field allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Enter adds a line (otherwise it is the caller's: submit).
    pub multiline: bool,
    /// Formatting, blocks, mentions and input rules.
    pub rich: bool,
}

impl Config {
    pub const SINGLE_LINE: Self = Self {
        multiline: false,
        rich: false,
    };
    pub const MULTI_LINE: Self = Self {
        multiline: true,
        rich: false,
    };
    pub const RICH: Self = Self {
        multiline: true,
        rich: true,
    };
}

/// Anchor (where selecting started) and head (where the caret is).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    #[must_use]
    pub fn caret(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// The head is before the anchor.
    #[must_use]
    pub fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// How far a caret move or deletion goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Grapheme,
    Word,
    /// To the start or end of the line (block).
    Line,
    Document,
}

/// Text being composed with an input method, not yet in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    /// Where it shows (the caret when composition started).
    pub at: usize,
    pub text: String,
    /// The IME's own selection inside `text` (bytes).
    pub selected: Range<usize>,
}

pub struct Editor {
    doc: Document,
    config: Config,
    sel: Selection,
    /// Formatting for the next typed text, set by toggling a mark with no
    /// selection (⌘B then type).
    stored: Option<Marks>,
    preedit: Option<Preedit>,
    undo: UndoManager,
    /// The selection before the change being recorded (Unicode positions,
    /// read by the undo manager when it records a step).
    before: Arc<Mutex<(usize, usize)>>,
    /// Where an undo or redo put the selection.
    restored: Arc<Mutex<Option<(Cursor, Cursor)>>>,
    /// In a run of typing: keep it in one undo step until a word ends.
    typing: bool,
    /// Bumped on every change (views redraw, fields notify listeners).
    version: u64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Editor {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self::with_document(Document::new(), config)
    }

    /// Edits an existing document (a saved draft).
    #[must_use]
    pub fn with_document(doc: Document, config: Config) -> Self {
        let mut undo = UndoManager::new(doc.loro());
        undo.set_merge_interval(0);
        undo.set_max_undo_steps(500);
        let before = Arc::new(Mutex::new((0, 0)));
        let restored = Arc::new(Mutex::new(None));
        {
            let body = doc.body().clone();
            let before = before.clone();
            undo.set_on_push(Some(Box::new(move |_, _, _| {
                let (anchor, head) = *lock(&before);
                let mut meta = UndoItemMeta::new();
                for pos in [anchor, head] {
                    if let Some(c) = body.get_cursor(pos, Side::Middle) {
                        meta.add_cursor(&c);
                    }
                }
                meta
            })));
            let restored = restored.clone();
            undo.set_on_pop(Some(Box::new(move |_, _, meta| {
                if let [a, h, ..] = meta.cursors.as_slice() {
                    *lock(&restored) = Some((a.cursor.clone(), h.cursor.clone()));
                }
            })));
        }
        let end = doc.len() - 1;
        let this = Self {
            doc,
            config,
            sel: Selection::caret(end),
            stored: None,
            preedit: None,
            undo,
            before,
            restored,
            typing: false,
            version: 0,
        };
        this.mark_before();
        this
    }

    #[must_use]
    pub fn document(&self) -> &Document {
        &self.doc
    }

    #[must_use]
    pub fn config(&self) -> Config {
        self.config
    }

    #[must_use]
    pub fn selection(&self) -> Selection {
        self.sel
    }

    #[must_use]
    pub fn version(&self) -> u64 {
        self.version
    }

    #[must_use]
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    /// The text without the final newline (what a single-line field holds).
    #[must_use]
    pub fn text(&self) -> &str {
        let t = self.doc.text();
        t.strip_suffix('\n').unwrap_or(t)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.doc.is_empty()
    }

    /// Formatting the next typed character gets.
    #[must_use]
    pub fn pending_marks(&self) -> Marks {
        self.stored
            .clone()
            .unwrap_or_else(|| self.doc.marks_at(self.sel.head))
    }

    /// The block type at the caret.
    #[must_use]
    pub fn block_at_caret(&self) -> &Block {
        &self.doc.line_of(self.sel.head).block
    }

    /// True if `mark` is on for the selection (or for typing at the caret).
    #[must_use]
    pub fn mark_active(&self, mark: Mark) -> bool {
        if self.sel.is_empty() {
            self.pending_marks().has(mark)
        } else {
            self.doc.all_have(self.sel.range(), mark)
        }
    }

    // ── transactions ────────────────────────────────────────────────────────

    /// Characters before byte `byte` (a character it falls inside counts):
    /// total and monotone, so a wrong position stays near where it was.
    fn unicode(&self, byte: usize) -> usize {
        self.doc
            .text()
            .char_indices()
            .take_while(|(i, _)| *i < byte)
            .count()
    }

    fn byte(&self, unicode: usize) -> usize {
        self.doc
            .text()
            .char_indices()
            .nth(unicode)
            .map_or(self.doc.len(), |(b, _)| b)
    }

    /// Remembers the selection the next undo step returns to.
    fn mark_before(&self) {
        *lock(&self.before) = (self.unicode(self.sel.anchor), self.unicode(self.sel.head));
    }

    /// Closes the pending change so the next edit is its own undo step.
    fn checkpoint(&mut self) {
        self.doc.commit();
        self.typing = false;
        self.mark_before();
    }

    /// Runs one edit as its own undo step.
    fn edit(&mut self, f: impl FnOnce(&mut Self)) {
        if self.typing {
            self.checkpoint();
        }
        f(self);
        self.doc.commit();
        self.mark_before();
        self.changed();
    }

    fn changed(&mut self) {
        self.version += 1;
        self.clamp();
    }

    fn clamp(&mut self) {
        let max = self.doc.len() - 1;
        self.sel.anchor = self.sel.anchor.min(max);
        self.sel.head = self.sel.head.min(max);
    }

    fn set_selection(&mut self, sel: Selection) {
        if sel != self.sel {
            self.stored = None;
        }
        self.sel = sel;
        self.clamp();
        if self.typing {
            self.checkpoint();
        } else {
            self.mark_before();
        }
    }

    /// Places the caret (or extends the selection to `pos`).
    pub fn move_to(&mut self, pos: usize, extend: bool) {
        let pos = self.snap(pos);
        let sel = if extend {
            Selection {
                anchor: self.sel.anchor,
                head: pos,
            }
        } else {
            Selection::caret(pos)
        };
        self.set_selection(sel);
    }

    /// Selects `anchor..head` exactly (clamped to grapheme boundaries).
    pub fn select(&mut self, anchor: usize, head: usize) {
        let sel = Selection {
            anchor: self.snap(anchor),
            head: self.snap(head),
        };
        self.set_selection(sel);
    }

    pub fn select_all(&mut self) {
        let end = self.doc.len() - 1;
        self.set_selection(Selection {
            anchor: 0,
            head: end,
        });
    }

    /// Selects the word (or the run of spaces or punctuation) at `pos`.
    pub fn select_word_at(&mut self, pos: usize) {
        let text = self.doc.text();
        let line = self.doc.line_of(pos);
        let content = text.get(line.range.clone()).unwrap_or_default();
        let local = pos.saturating_sub(line.range.start).min(content.len());
        let mut range = line.range.start..line.range.start;
        for (i, w) in content.split_word_bound_indices() {
            if local >= i && local < i + w.len() || (local == content.len() && i + w.len() == local)
            {
                range = line.range.start + i..line.range.start + i + w.len();
                if local < i + w.len() {
                    break;
                }
            }
        }
        self.select(range.start, range.end);
    }

    /// Selects the whole line (block) at `pos`.
    pub fn select_line_at(&mut self, pos: usize) {
        let line = self.doc.line_of(pos).range.clone();
        self.select(line.start, line.end);
    }

    // ── movement ────────────────────────────────────────────────────────────

    /// The nearest grapheme boundary at or before `pos`, within the text.
    fn snap(&self, pos: usize) -> usize {
        let text = self.doc.text();
        let mut pos = pos.min(text.len() - 1);
        while !text.is_char_boundary(pos) {
            pos -= 1;
        }
        let mut cursor = GraphemeCursor::new(pos, text.len(), true);
        match cursor.is_boundary(text, 0) {
            Ok(true) => pos,
            _ => {
                let mut c = GraphemeCursor::new(pos, text.len(), true);
                c.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
            }
        }
    }

    fn next_grapheme(&self, pos: usize) -> usize {
        let text = self.doc.text();
        let mut c = GraphemeCursor::new(pos, text.len(), true);
        c.next_boundary(text, 0)
            .ok()
            .flatten()
            .unwrap_or(text.len())
            .min(text.len() - 1)
    }

    fn prev_grapheme(&self, pos: usize) -> usize {
        let text = self.doc.text();
        let mut c = GraphemeCursor::new(pos, text.len(), true);
        c.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
    }

    /// Start of the word before `pos` (skipping spaces and punctuation; a
    /// line start is a stop).
    fn prev_word(&self, pos: usize) -> usize {
        let text = self.doc.text();
        let pos = text.floor_char_boundary(pos);
        let before = text.get(..pos).unwrap_or_default();
        if before.ends_with('\n') {
            return pos - 1;
        }
        for (start, w) in before.split_word_bound_indices().rev() {
            if w == "\n" {
                return start + 1;
            }
            if is_word(w) {
                return start;
            }
        }
        0
    }

    /// End of the word after `pos` (skipping spaces and punctuation; a line
    /// end is a stop).
    fn next_word(&self, pos: usize) -> usize {
        let text = self.doc.text();
        let end = text.len() - 1;
        let pos = text.floor_char_boundary(pos);
        if pos < end && text.get(pos..).unwrap_or_default().starts_with('\n') {
            return pos + 1;
        }
        for (i, w) in text
            .get(pos..end)
            .unwrap_or_default()
            .split_word_bound_indices()
        {
            if w == "\n" {
                return pos + i;
            }
            if is_word(w) {
                return pos + i + w.len();
            }
        }
        end
    }

    /// Where `unit` steps lead from `pos`.
    #[must_use]
    pub fn step(&self, pos: usize, unit: Unit, forward: bool) -> usize {
        let line = self.doc.line_of(pos);
        match (unit, forward) {
            (Unit::Grapheme, true) => self.next_grapheme(pos),
            (Unit::Grapheme, false) => self.prev_grapheme(pos),
            (Unit::Word, true) => self.next_word(pos),
            (Unit::Word, false) => self.prev_word(pos),
            (Unit::Line, true) => line.range.end,
            (Unit::Line, false) => line.range.start,
            (Unit::Document, true) => self.doc.len() - 1,
            (Unit::Document, false) => 0,
        }
    }

    /// Moves the caret (or extends the selection) by `unit`. Without
    /// extending, a selection collapses to its start or end first.
    pub fn move_by(&mut self, unit: Unit, forward: bool, extend: bool) {
        if !extend && !self.sel.is_empty() && unit == Unit::Grapheme {
            let r = self.sel.range();
            self.move_to(if forward { r.end } else { r.start }, false);
            return;
        }
        let to = self.step(self.sel.head, unit, forward);
        self.move_to(to, extend);
    }

    // ── typing and deleting ────────────────────────────────────────────────

    fn delete_selection(&mut self) -> bool {
        if self.sel.is_empty() {
            return false;
        }
        let r = self.sel.range();
        self.doc.delete(r.clone());
        self.sel = Selection::caret(r.start);
        true
    }

    /// Types `text` at the caret (replacing the selection). Newlines in
    /// `text` become line breaks in multi-line fields and spaces otherwise.
    pub fn insert_text(&mut self, text: &str) {
        if text.contains(['\n', '\r']) {
            self.paste(&Fragment::from_plain(text));
            return;
        }
        if text.is_empty() {
            return;
        }
        let word_end = text.chars().all(char::is_whitespace);
        if !self.typing || !self.sel.is_empty() {
            if self.typing {
                self.checkpoint();
            }
            self.mark_before();
        }
        self.delete_selection();
        let at = self.sel.head;
        let in_code = self.block_at_caret().is_code();
        let marks = if !self.config.rich || in_code {
            Marks::default()
        } else {
            self.stored.clone().unwrap_or_else(|| self.doc.marks_at(at))
        };
        self.doc.insert_text(at, text, &marks);
        let end = at + text.len();
        self.sel = Selection::caret(end);
        self.typing = true;
        self.changed();
        if self.config.rich && !in_code && text.chars().count() == 1 {
            self.input_rules();
        }
        if word_end && self.typing {
            self.checkpoint();
        }
    }

    /// Removes all the text (one undo step), as after a form is sent.
    pub fn clear(&mut self) {
        self.select_all();
        if !self.sel.is_empty() {
            self.edit(|e| {
                e.delete_selection();
            });
        }
    }

    /// Backspace (`forward = false`) or Delete, by `unit`.
    pub fn delete(&mut self, unit: Unit, forward: bool) {
        if !self.sel.is_empty() {
            self.edit(|e| {
                e.delete_selection();
            });
            return;
        }
        let pos = self.sel.head;
        let line_i = self.doc.line_at(pos);
        let line = self.doc.line(line_i).clone();
        // Backspace at the start of a formatted block unformats it first.
        if !forward && pos == line.range.start && line.block != Block::Paragraph {
            let block = match line.block {
                Block::List { kind, indent } if indent > 0 => Block::List {
                    kind,
                    indent: indent - 1,
                },
                _ => Block::Paragraph,
            };
            self.edit(|e| e.doc.set_block(pos..pos, &block));
            return;
        }
        let to = self.step(pos, unit, forward);
        let range = if forward { pos..to } else { to..pos };
        if range.is_empty() {
            return;
        }
        self.edit(|e| {
            e.doc.delete(range.clone());
            e.sel = Selection::caret(range.start);
        });
    }

    /// Enter. Returns `false` in a single-line field (the caller submits).
    pub fn newline(&mut self) -> bool {
        if !self.config.multiline {
            return false;
        }
        self.edit(|e| {
            e.delete_selection();
            let pos = e.sel.head;
            let line = e.doc.line_of(pos).clone();
            let empty = line.range.is_empty();
            // Enter on an empty list item, quote or last code line leaves it.
            let leave = empty
                && match &line.block {
                    Block::List { .. } | Block::Quote => true,
                    Block::Code { .. } => {
                        let next = e.doc.lines().get(e.doc.line_at(pos) + 1);
                        !next.is_some_and(|n| n.block.is_code())
                    }
                    Block::Paragraph => false,
                };
            if leave {
                let block = match line.block {
                    Block::List { kind, indent } if indent > 0 => Block::List {
                        kind,
                        indent: indent - 1,
                    },
                    _ => Block::Paragraph,
                };
                e.doc.set_block(pos..pos, &block);
            } else {
                let marks = e.pending_marks();
                e.doc.split_line(pos);
                e.sel = Selection::caret(pos + 1);
                if e.config.rich && !marks.is_plain() && !line.block.is_code() {
                    e.stored = Some(Marks {
                        link: None,
                        ..marks
                    });
                }
            }
        });
        true
    }

    // ── formatting ─────────────────────────────────────────────────────────

    /// ⌘B and friends: on the selection, or for the next typed text.
    pub fn toggle_mark(&mut self, mark: Mark) {
        if !self.config.rich {
            return;
        }
        if self.sel.is_empty() {
            let mut marks = self.pending_marks();
            let on = !marks.has(mark);
            marks.set(mark, on);
            self.stored = Some(marks);
            self.version += 1;
            return;
        }
        let range = self.sel.range();
        let on = !self.doc.all_have(range.clone(), mark);
        self.edit(|e| e.doc.set_mark(range, mark, on));
    }

    /// Turns the selected lines into `block`, or back into paragraphs when
    /// they already are that kind.
    pub fn toggle_block(&mut self, block: &Block) {
        if !self.config.rich {
            return;
        }
        let range = self.sel.range();
        let first = self.doc.line_at(range.start);
        let last = self.doc.line_at(range.end);
        let all = self
            .doc
            .lines_in(first..=last)
            .iter()
            .all(|l| l.block.same_kind(block));
        let target = if all { Block::Paragraph } else { block.clone() };
        self.edit(|e| e.doc.set_block(range, &target));
    }

    /// Tab / Shift-Tab in a list: nest or un-nest; in a code block: indent
    /// or outdent by four spaces. Returns `false` anywhere else (Tab then
    /// moves focus, so the editor never traps the keyboard).
    pub fn indent(&mut self, deeper: bool) -> bool {
        let range = self.sel.range();
        let first = self.doc.line_at(range.start);
        let last = self.doc.line_at(range.end);
        let lines: Vec<_> = self.doc.lines_in(first..=last).to_vec();
        if lines.iter().all(|l| l.block.is_code()) {
            self.indent_code(&lines, deeper);
            return true;
        }
        if !lines.iter().all(|l| matches!(l.block, Block::List { .. })) {
            return false;
        }
        self.edit(|e| {
            for l in &lines {
                if let Block::List { kind, indent } = l.block {
                    let indent = if deeper {
                        (indent + 1).min(MAX_INDENT)
                    } else {
                        indent.saturating_sub(1)
                    };
                    e.doc
                        .set_block(l.range.start..l.range.start, &Block::List { kind, indent });
                }
            }
        });
        true
    }

    /// Code-block Tab: four spaces at the caret, or at the start of every
    /// selected line; Shift-Tab removes up to four leading spaces per line.
    fn indent_code(&mut self, lines: &[crate::LineInfo], deeper: bool) {
        const TAB: &str = "    ";
        if deeper && self.sel.is_empty() {
            let at = self.sel.head;
            self.edit(|e| {
                e.doc.insert_text(at, TAB, &Marks::default());
                e.sel = Selection::caret(at + TAB.len());
            });
            return;
        }
        // (line start, bytes added (+) or removed (−)), applied last line first.
        let changes: Vec<(usize, isize)> = lines
            .iter()
            .map(|l| {
                if deeper {
                    (l.range.start, TAB.len().cast_signed())
                } else {
                    let content = self.doc.slice(l.range.clone());
                    let spaces = content
                        .bytes()
                        .take(TAB.len())
                        .take_while(|b| *b == b' ')
                        .count();
                    (l.range.start, -spaces.cast_signed())
                }
            })
            .collect();
        let shift = |pos: usize| -> usize {
            let mut out = pos.cast_signed();
            for &(start, delta) in &changes {
                if start <= pos {
                    // A position inside removed spaces moves to the line start.
                    out += delta.max(start.cast_signed() - pos.cast_signed());
                }
            }
            usize::try_from(out).unwrap_or(0)
        };
        let sel = Selection {
            anchor: shift(self.sel.anchor),
            head: shift(self.sel.head),
        };
        self.edit(|e| {
            for &(start, delta) in changes.iter().rev() {
                if delta > 0 {
                    e.doc.insert_text(start, TAB, &Marks::default());
                } else if delta < 0 {
                    e.doc.delete(start..start + delta.unsigned_abs());
                }
            }
            e.sel = sel;
        });
    }

    /// Links the selection to `url` (http, https or mailto), or removes the
    /// link with `None`. With no selection, inserts the URL as linked text.
    pub fn set_link(&mut self, url: Option<&str>) {
        if !self.config.rich {
            return;
        }
        let url = url.and_then(crate::safe_url);
        if self.sel.is_empty() {
            if let Some(url) = url {
                let mut line = Line::default();
                line.push_text(
                    &url,
                    &Marks {
                        link: Some(url.clone()),
                        ..Marks::default()
                    },
                );
                self.paste(&Fragment { lines: vec![line] });
            }
            return;
        }
        let range = self.sel.range();
        self.edit(|e| e.doc.set_link(range, url.as_deref()));
    }

    /// Inserts a mention chip and a space after it.
    pub fn insert_mention(&mut self, mention: &Mention) {
        if !self.config.rich {
            return;
        }
        self.edit(|e| {
            e.delete_selection();
            let at = e.sel.head;
            e.doc.insert_mention(at, mention);
            let after = at + OBJECT.len_utf8();
            e.doc.insert_text(after, " ", &Marks::default());
            e.sel = Selection::caret(after + 1);
        });
    }

    // ── clipboard ──────────────────────────────────────────────────────────

    /// The selection as a fragment (for copy).
    #[must_use]
    pub fn selected_fragment(&self) -> Fragment {
        self.doc.fragment(self.sel.range())
    }

    /// Cut: the selection as a fragment, then deleted.
    pub fn cut(&mut self) -> Fragment {
        let f = self.selected_fragment();
        if !self.sel.is_empty() {
            self.edit(|e| {
                e.delete_selection();
            });
        }
        f
    }

    /// Pastes `fragment` over the selection. Plain fields keep only the
    /// text (single-line fields join lines with spaces).
    pub fn paste(&mut self, fragment: &Fragment) {
        let fragment = self.fit(fragment);
        if fragment.lines.is_empty() {
            return;
        }
        self.edit(|e| {
            e.delete_selection();
            let at = e.sel.head;
            let end = e.doc.insert_fragment(at, &fragment);
            e.sel = Selection::caret(end);
        });
    }

    /// `fragment` reduced to what this field allows.
    fn fit(&self, fragment: &Fragment) -> Fragment {
        if self.config.rich {
            // Inside a code block everything pastes as code text.
            if self.block_at_caret().is_code() {
                let code = self.block_at_caret().clone();
                return Fragment {
                    lines: fragment
                        .lines
                        .iter()
                        .map(|l| {
                            let mut line = Line::new(code.clone());
                            line.push_text(&l.plain_text(), &Marks::default());
                            line
                        })
                        .collect(),
                };
            }
            return fragment.clone();
        }
        let plain = |l: &Line| {
            let mut line = Line::default();
            line.push_text(&l.plain_text(), &Marks::default());
            line
        };
        if self.config.multiline {
            Fragment {
                lines: fragment.lines.iter().map(plain).collect(),
            }
        } else {
            let joined = fragment
                .lines
                .iter()
                .map(Line::plain_text)
                .collect::<Vec<_>>()
                .join(" ");
            let mut line = Line::default();
            line.push_text(&joined, &Marks::default());
            Fragment { lines: vec![line] }
        }
    }

    // ── IME composition ─────────────────────────────────────────────────────

    /// The input method shows `text` as composition in progress (marked,
    /// underlined); `selected` is its caret or selection inside `text`. It is
    /// not part of the document (or of undo, or of a synced draft) until
    /// [`Self::commit_preedit`].
    pub fn set_preedit(&mut self, text: &str, selected: Option<Range<usize>>) {
        if text.is_empty() {
            self.preedit = None;
            self.version += 1;
            return;
        }
        if self.preedit.is_none() && !self.sel.is_empty() {
            self.edit(|e| {
                e.delete_selection();
            });
        }
        let at = self.preedit.as_ref().map_or(self.sel.head, |p| p.at);
        let selected = selected
            .filter(|r| {
                r.end <= text.len()
                    && text.is_char_boundary(r.start)
                    && text.is_char_boundary(r.end)
            })
            .unwrap_or(text.len()..text.len());
        self.preedit = Some(Preedit {
            at,
            text: text.to_owned(),
            selected,
        });
        self.version += 1;
    }

    /// The input method confirms `text`: it is typed into the document.
    pub fn commit_preedit(&mut self, text: &str) {
        if let Some(p) = self.preedit.take() {
            self.sel = Selection::caret(p.at);
        }
        self.insert_text(text);
        self.version += 1;
    }

    /// Composition cancelled.
    pub fn cancel_preedit(&mut self) {
        if self.preedit.take().is_some() {
            self.version += 1;
        }
    }

    // ── undo ────────────────────────────────────────────────────────────────

    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.typing || self.undo.can_undo()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.undo.can_redo()
    }

    pub fn undo(&mut self) -> bool {
        self.history(true)
    }

    pub fn redo(&mut self) -> bool {
        self.history(false)
    }

    fn history(&mut self, undo: bool) -> bool {
        self.preedit = None;
        self.doc.commit();
        self.typing = false;
        *lock(&self.restored) = None;
        let done = if undo {
            self.undo.undo()
        } else {
            self.undo.redo()
        }
        .unwrap_or(false);
        if !done {
            return false;
        }
        self.doc.reload();
        let restored = lock(&self.restored).take();
        if let Some((a, h)) = restored {
            let pos = |c: &Cursor| {
                self.doc
                    .loro()
                    .get_cursor_pos(c)
                    .ok()
                    .map(|r| self.byte(r.current.pos))
            };
            if let (Some(a), Some(h)) = (pos(&a), pos(&h)) {
                self.sel = Selection { anchor: a, head: h };
            }
        }
        self.stored = None;
        self.changed();
        self.mark_before();
        true
    }

    // ── input rules (Notion / Tiptap) ──────────────────────────────────────

    /// After typing one character: markdown shortcuts become formatting.
    /// The conversion is its own undo step, so ⌘Z brings the typed markers
    /// back.
    fn input_rules(&mut self) {
        let pos = self.sel.head;
        let line = self.doc.line_of(pos).clone();
        let before = self.doc.slice(line.range.start..pos).to_owned();
        if line.block == Block::Paragraph
            && let Some((block, marker_len)) = block_rule(&before)
        {
            self.checkpoint();
            self.edit(|e| {
                let start = line.range.start;
                e.doc.delete(start..start + marker_len);
                e.doc.set_block(start..start, &block);
                e.sel = Selection::caret(pos - marker_len);
            });
            return;
        }
        if let Some(rule) = mark_rule(&before) {
            self.checkpoint();
            let base = line.range.start;
            self.edit(|e| {
                let open = base + rule.open.start..base + rule.open.end;
                let close = base + rule.close.start..base + rule.close.end;
                e.doc.delete(close.clone());
                e.doc.delete(open.clone());
                let content = open.start..close.start - open.len();
                e.doc.set_mark(content.clone(), rule.mark, true);
                e.sel = Selection::caret(content.end);
                // Typing on after the converted text is not formatted.
                let mut marks = e.doc.marks_at(content.end);
                marks.set(rule.mark, false);
                e.stored = Some(marks);
            });
        }
    }

    /// The document as text with markers dropped: for tests and debugging.
    #[must_use]
    pub fn debug_text(&self) -> String {
        let mut out = String::new();
        for line in self.doc.lines() {
            let prefix = match &line.block {
                Block::Paragraph => String::new(),
                Block::List {
                    kind: ListKind::Bullet,
                    indent,
                } => format!("{}- ", "  ".repeat(usize::from(*indent))),
                Block::List {
                    kind: ListKind::Ordered,
                    indent,
                } => format!("{}1. ", "  ".repeat(usize::from(*indent))),
                Block::Quote => "> ".into(),
                Block::Code { .. } => "    ".into(),
            };
            out.push_str(&prefix);
            for span in &line.spans {
                let t = match &span.mention {
                    Some(m) => m.display(),
                    None => self.doc.slice(span.range.clone()).to_owned(),
                };
                let mut t = t;
                let m = &span.marks;
                for (on, wrap) in [
                    (m.code, "`"),
                    (m.bold, "**"),
                    (m.italic, "_"),
                    (m.strike, "~~"),
                    (m.spoiler, "||"),
                ] {
                    if on {
                        t = format!("{wrap}{t}{wrap}");
                    }
                }
                out.push_str(&t);
            }
            out.push('\n');
        }
        out
    }

    /// Inline content as a fragment (whole document).
    #[must_use]
    pub fn to_fragment(&self) -> Fragment {
        self.doc.to_fragment()
    }

    /// Replaces everything (clears the field, loads a draft).
    pub fn set_fragment(&mut self, fragment: &Fragment) {
        self.edit(|e| {
            let end = e.doc.len();
            e.doc.delete(0..end);
            let at = e.doc.insert_fragment(0, fragment);
            e.sel = Selection::caret(at);
        });
    }

    /// Plain text content (mentions as "@label"), lines joined with `\n`.
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.doc.to_fragment().plain_text()
    }

    /// Whether the inline at the caret is a mention (for chips' a11y).
    #[must_use]
    pub fn mention_at_caret(&self) -> Option<&Mention> {
        self.doc.mention_at(self.sel.head)
    }

    /// Inline items of the whole document (for tests).
    #[must_use]
    pub fn inlines(&self) -> Vec<Inline> {
        self.doc
            .to_fragment()
            .lines
            .into_iter()
            .flat_map(|l| l.inlines)
            .collect()
    }
}

fn is_word(w: &str) -> bool {
    w.chars().any(|c| c.is_alphanumeric() || c == OBJECT)
}

/// `- `, `* `, `+ `, `1. `, `> `, ```` ``` ```` at the start of a paragraph.
fn block_rule(before: &str) -> Option<(Block, usize)> {
    match before {
        "- " | "* " | "+ " => return Some((Block::bullet(), 2)),
        "> " => return Some((Block::Quote, 2)),
        "```" => return Some((Block::code(), 3)),
        _ => {}
    }
    let digits = before.strip_suffix(". ")?;
    (!digits.is_empty() && digits.len() <= 3 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some((Block::ordered(), before.len()))
}

struct MarkRule {
    mark: Mark,
    open: Range<usize>,
    close: Range<usize>,
}

/// `**b**`, `__b__`, `*i*`, `_i_`, `~~s~~`, `` `c` ``, `||s||` just closed at
/// the end of `before`.
fn mark_rule(before: &str) -> Option<MarkRule> {
    const RULES: [(&str, Mark); 7] = [
        ("**", Mark::Bold),
        ("__", Mark::Bold),
        ("~~", Mark::Strike),
        ("||", Mark::Spoiler),
        ("`", Mark::Code),
        ("*", Mark::Italic),
        ("_", Mark::Italic),
    ];
    for (marker, mark) in RULES {
        let Some(head) = before.strip_suffix(marker) else {
            continue;
        };
        // A single marker must not be half of a double one (`**` typed so far).
        if marker.len() == 1 && head.ends_with(marker) {
            continue;
        }
        let Some(open) = head.rfind(marker) else {
            continue;
        };
        // `open` is where `marker` starts, so both always succeed.
        let Some((prefix, rest)) = head.split_at_checked(open) else {
            continue;
        };
        let Some(content) = rest.strip_prefix(marker) else {
            continue;
        };
        if content.is_empty()
            || content.starts_with(' ')
            || content.ends_with(' ')
            || content.contains(OBJECT)
        {
            continue;
        }
        if marker.len() == 1 {
            // `**x*` is not italic, and `_` inside words (snake_case) stays.
            if prefix.ends_with(marker) {
                continue;
            }
            if marker == "_" && prefix.chars().last().is_some_and(char::is_alphanumeric) {
                continue;
            }
        }
        return Some(MarkRule {
            mark,
            open: open..open + marker.len(),
            close: head.len()..before.len(),
        });
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn rich(text: &str) -> Editor {
        let mut e = Editor::new(Config::RICH);
        for c in text.chars() {
            e.insert_text(&c.to_string());
        }
        e
    }

    pub(crate) fn typed(e: &mut Editor, text: &str) {
        for c in text.chars() {
            e.insert_text(&c.to_string());
        }
    }

    #[test]
    fn the_caret_steps_over_whole_graphemes() {
        // e + combining acute, a family emoji (ZWJ sequence), a flag.
        let mut e = Editor::new(Config::SINGLE_LINE);
        e.insert_text("ae\u{301}👨‍👩‍👧🇯🇵z");
        e.move_by(Unit::Document, false, false);
        let mut stops = vec![e.selection().head];
        for _ in 0..5 {
            e.move_by(Unit::Grapheme, true, false);
            stops.push(e.selection().head);
        }
        assert_eq!(stops, [0, 1, 4, 22, 30, 31]);
        // Backspace removes a whole cluster; the caret never splits one.
        e.move_to(22, false);
        e.delete(Unit::Grapheme, false);
        assert_eq!(e.text(), "ae\u{301}🇯🇵z");
        e.move_to(6, false); // inside the flag
        assert_eq!(e.selection().head, 4);
    }

    #[test]
    fn a_word_step_from_inside_a_character_stays_near_it() {
        // "ö" is bytes 7..9: 8 is inside it; 99 is past the end.
        let mut e = Editor::new(Config::MULTI_LINE);
        e.insert_text("hello wörld");
        assert_eq!(e.step(8, Unit::Word, false), 6);
        assert_eq!(e.step(8, Unit::Word, true), 12);
        assert_eq!(e.step(99, Unit::Word, false), 12, "the end, not the start");
        assert_eq!(e.unicode(8), 8);
        assert_eq!(e.unicode(99), 12);
    }

    #[test]
    fn words_lines_and_the_document_are_steps_too() {
        let mut e = Editor::new(Config::MULTI_LINE);
        e.insert_text("hello, big world");
        e.move_by(Unit::Word, false, false);
        assert_eq!(e.selection().head, 11);
        e.move_by(Unit::Word, false, false);
        assert_eq!(e.selection().head, 7);
        e.move_by(Unit::Word, true, false);
        assert_eq!(e.selection().head, 10);
        e.delete(Unit::Word, false);
        assert_eq!(e.text(), "hello,  world");
        e.move_by(Unit::Line, false, true);
        assert_eq!(e.selection().range(), 0..7);
        e.move_by(Unit::Grapheme, true, false);
        assert_eq!(e.selection(), Selection::caret(7), "a selection collapses");
        e.move_by(Unit::Line, true, false);
        e.delete(Unit::Line, false);
        assert_eq!(e.text(), "");
    }

    #[test]
    fn tab_in_a_code_block_indents_by_four_spaces() {
        let mut e = rich("```");
        typed(&mut e, "a");
        e.newline();
        typed(&mut e, "b");
        assert!(e.indent(true));
        assert_eq!(e.plain_text(), "a\nb    ");
        // Indent both lines, then outdent them; the selection follows.
        e.select_all();
        assert!(e.indent(true));
        assert_eq!(e.plain_text(), "    a\n    b    ");
        assert!(e.indent(false));
        assert!(e.indent(false));
        assert_eq!(e.plain_text(), "a\nb    ");
        assert_eq!(e.selection().range(), 0..e.text().len());
        // Outside code and lists Tab is not the editor's.
        let mut p = rich("plain");
        assert!(!p.indent(true));
    }

    #[test]
    fn lists_continue_nest_and_end_like_notion() {
        let mut e = rich("- one");
        assert_eq!(e.debug_text(), "- one\n");
        e.newline();
        typed(&mut e, "two");
        assert_eq!(e.debug_text(), "- one\n- two\n");
        assert!(e.indent(true));
        assert_eq!(e.debug_text(), "- one\n  - two\n");
        e.newline();
        e.newline(); // empty nested item: un-nest
        assert_eq!(e.debug_text(), "- one\n  - two\n- \n");
        e.newline(); // empty item: leave the list
        assert_eq!(e.debug_text(), "- one\n  - two\n\n");
        // Backspace at the start of a list item un-nests, then unformats.
        e.move_to(4, false);
        e.delete(Unit::Grapheme, false);
        assert_eq!(e.debug_text(), "- one\n- two\n\n");
        e.move_to(0, false);
        e.delete(Unit::Grapheme, false);
        assert_eq!(e.debug_text(), "one\n- two\n\n");
        assert!(!e.indent(true), "Tab outside a list moves focus");
    }

    #[test]
    fn markdown_shortcuts_turn_into_blocks() {
        assert_eq!(rich("1. a").debug_text(), "1. a\n");
        assert_eq!(rich("> a").debug_text(), "> a\n");
        assert_eq!(rich("```x").debug_text(), "    x\n");
        assert_eq!(
            rich("a - b").debug_text(),
            "a - b\n",
            "only at the line start"
        );
        // Inside a code block nothing converts.
        assert_eq!(rich("```**x**").debug_text(), "    **x**\n");
    }

    #[test]
    fn markdown_marks_convert_as_you_type() {
        assert_eq!(rich("a **bold** b").debug_text(), "a **bold** b\n");
        let e = rich("a **bold** b");
        assert_eq!(e.plain_text(), "a bold b", "markers are gone");
        assert_eq!(rich("_it_").debug_text(), "_it_\n");
        assert_eq!(rich("~~gone~~").debug_text(), "~~gone~~\n");
        assert_eq!(rich("`code`").debug_text(), "`code`\n");
        assert_eq!(rich("||secret||").debug_text(), "||secret||\n");
        assert_eq!(rich("snake_case_name").plain_text(), "snake_case_name");
        assert_eq!(rich("2 * 3 * 4").plain_text(), "2 * 3 * 4");
        assert_eq!(rich("**x*").plain_text(), "**x*");
    }

    #[test]
    fn undo_reverts_the_conversion_then_the_typing() {
        let mut e = rich("**b**");
        assert_eq!(e.plain_text(), "b");
        assert!(e.undo());
        assert_eq!(e.plain_text(), "**b**", "⌘Z brings the markers back");
        assert_eq!(e.selection(), Selection::caret(5));
        assert!(e.redo());
        assert_eq!(e.plain_text(), "b");
        let mut e = rich("- x");
        e.undo();
        assert_eq!(e.plain_text(), "");
        assert_eq!(e.block_at_caret(), &Block::bullet());
        e.undo();
        assert_eq!(e.plain_text(), "- ", "the typed marker is back");
        assert_eq!(e.block_at_caret(), &Block::Paragraph);
    }

    #[test]
    fn typing_undoes_word_by_word_and_restores_the_caret() {
        let mut e = rich("one two three");
        e.undo();
        assert_eq!(e.plain_text(), "one two ");
        assert_eq!(e.selection(), Selection::caret(8));
        e.undo();
        assert_eq!(e.plain_text(), "one ");
        e.redo();
        assert_eq!(e.plain_text(), "one two ");
        // A selection change ends the run: the next typing is its own step.
        e.move_to(0, false);
        typed(&mut e, "X");
        e.undo();
        assert_eq!(e.plain_text(), "one two ");
    }

    #[test]
    fn marks_toggle_on_selections_and_for_the_next_text() {
        let mut e = rich("hello");
        e.select(0, 5);
        e.toggle_mark(Mark::Bold);
        assert!(e.mark_active(Mark::Bold));
        e.toggle_mark(Mark::Bold);
        assert!(!e.mark_active(Mark::Bold));
        // ⌘I with no selection, then type.
        e.move_to(5, false);
        e.toggle_mark(Mark::Italic);
        typed(&mut e, "!");
        assert_eq!(e.debug_text(), "hello_!_\n");
        // Plain fields ignore formatting.
        let mut p = Editor::new(Config::MULTI_LINE);
        p.insert_text("x");
        p.select_all();
        p.toggle_mark(Mark::Bold);
        assert!(!p.mark_active(Mark::Bold));
    }

    #[test]
    fn ime_composition_stays_out_of_the_document_until_committed() {
        let mut e = rich("ab");
        e.select(0, 1);
        e.set_preedit("ni", None);
        assert_eq!(e.plain_text(), "b", "the selection was replaced");
        assert_eq!(e.preedit().map(|p| p.at), Some(0));
        e.set_preedit("nih", Some(1..1));
        assert_eq!(e.preedit().unwrap().selected, 1..1);
        e.commit_preedit("你");
        assert_eq!(e.plain_text(), "你b");
        assert_eq!(e.selection(), Selection::caret("你".len()));
        assert!(e.preedit().is_none());
        e.set_preedit("x", None);
        e.cancel_preedit();
        assert_eq!(e.plain_text(), "你b");
    }

    #[test]
    fn paste_fits_the_field() {
        let f = {
            let mut f = Fragment::from_plain("one\ntwo");
            f.lines[0].inlines = vec![Inline::Text {
                text: "one".into(),
                marks: Marks::default().with(Mark::Bold),
            }];
            f.lines[1].block = Block::bullet();
            f
        };
        let mut single = Editor::new(Config::SINGLE_LINE);
        single.paste(&f);
        assert_eq!(single.text(), "one two");
        let mut multi = Editor::new(Config::MULTI_LINE);
        multi.paste(&f);
        assert_eq!(multi.debug_text(), "one\ntwo\n");
        let mut r = Editor::new(Config::RICH);
        r.paste(&f);
        assert_eq!(r.debug_text(), "**one**\n- two\n");
        // Into a code block, everything is code text.
        let mut c = rich("```");
        c.paste(&f);
        assert_eq!(c.debug_text(), "    one\n    two\n");
        // Typed newlines (from the IME or a paste of plain text) break lines.
        let mut t = Editor::new(Config::MULTI_LINE);
        t.insert_text("a\nb");
        assert_eq!(t.text(), "a\nb");
    }

    #[test]
    fn mentions_are_one_step_and_one_backspace() {
        let mut e = rich("hi ");
        e.insert_mention(&Mention::user("u1", "Mei"));
        assert_eq!(e.plain_text(), "hi @Mei ");
        e.move_by(Unit::Grapheme, false, false);
        e.move_by(Unit::Grapheme, false, false);
        assert_eq!(e.selection().head, 3);
        assert_eq!(e.mention_at_caret().map(|m| m.label.as_str()), Some("Mei"));
        e.move_by(Unit::Grapheme, true, false);
        e.delete(Unit::Grapheme, false);
        assert_eq!(e.plain_text(), "hi  ");
    }

    #[test]
    fn enter_in_a_single_line_field_is_for_the_caller() {
        let mut e = Editor::new(Config::SINGLE_LINE);
        e.insert_text("query");
        assert!(!e.newline());
        assert_eq!(e.text(), "query");
    }
}
