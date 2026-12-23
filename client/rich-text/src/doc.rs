//! The document: one Loro rich text (see [`crate::schema`] for its layout),
//! with a plain-Rust view of its lines and spans for layout and export.
//!
//! All positions are UTF-8 byte offsets into [`Document::text`]; Loro's
//! Unicode positions are converted at the boundary.

use std::ops::Range;

use loro::{ExportMode, LoroDoc, LoroText, LoroValue, TextDelta};

use crate::fragment::{Fragment, Inline, Line};
use crate::schema::{self, Block, ListKind, MAX_INDENT, Mark, Marks, Mention, OBJECT, key};

/// A run of one formatting inside a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// Byte range in the document text.
    pub range: Range<usize>,
    pub marks: Marks,
    /// Set when this span is one mention object character.
    pub mention: Option<Mention>,
}

/// One block as laid out: its content range (without the newline), type and
/// spans (covering the content exactly, in order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineInfo {
    pub range: Range<usize>,
    pub block: Block,
    pub spans: Vec<Span>,
}

/// What [`Document::line`] answers past the end: an empty paragraph.
static NO_LINE: LineInfo = LineInfo {
    range: 0..0,
    block: Block::Paragraph,
    spans: Vec::new(),
};

/// A Kizuna rich-text document.
pub struct Document {
    doc: LoroDoc,
    body: LoroText,
    text: String,
    lines: Vec<LineInfo>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

/// The peer that writes every new document's first newline. Two devices that
/// create the same draft offline write the same operation, so their copies
/// merge into one document instead of two empty lines.
const GENESIS_PEER: u64 = 0;

/// The document's root map of notes ([`Document::set_note`]).
const NOTES: &str = "notes";

impl Document {
    /// An empty document (one empty paragraph).
    #[must_use]
    pub fn new() -> Self {
        let doc = LoroDoc::new();
        doc.config_text_style(schema::style_config());
        let body = doc.get_text("body");
        let peer = doc.peer_id();
        // Infallible for a fresh doc: setting a peer id only fails mid-transaction.
        let _ = doc.set_peer_id(GENESIS_PEER);
        let _ = body.insert(0, "\n");
        doc.commit();
        let _ = doc.set_peer_id(peer);
        let mut this = Self {
            doc,
            body,
            text: String::new(),
            lines: Vec::new(),
        };
        this.refresh();
        this
    }

    /// A document holding `fragment`.
    #[must_use]
    pub fn from_fragment(fragment: &Fragment) -> Self {
        let mut doc = Self::new();
        doc.insert_fragment(0, fragment);
        doc.commit();
        doc
    }

    /// Loads a document saved with [`Document::export`] (a draft from storage
    /// or another device).
    ///
    /// # Errors
    /// If the bytes are not a Loro document.
    pub fn import(bytes: &[u8]) -> Result<Self, loro::LoroError> {
        let doc = LoroDoc::new();
        doc.config_text_style(schema::style_config());
        doc.import(bytes)?;
        let body = doc.get_text("body");
        let mut this = Self {
            doc,
            body,
            text: String::new(),
            lines: Vec::new(),
        };
        if this.body.len_utf8() == 0 || !this.body.to_string().ends_with('\n') {
            let _ = this.body.insert_utf8(this.body.len_utf8(), "\n");
            this.doc.commit();
        }
        this.refresh();
        Ok(this)
    }

    /// The whole document with its history (for drafts and sync).
    ///
    /// # Errors
    /// If Loro cannot encode it.
    pub fn export(&self) -> Result<Vec<u8>, loro::LoroEncodeError> {
        self.doc.commit();
        self.doc.export(ExportMode::Snapshot)
    }

    /// Keeps `value` beside the text under `name` (what a draft replies to), or takes it away.
    /// It is no part of the text: an app that doesn't know the name reads the same words.
    ///
    /// # Errors
    /// If Loro cannot write it.
    pub fn set_note(&self, name: &str, value: Option<&str>) -> Result<(), loro::LoroError> {
        let notes = self.doc.get_map(NOTES);
        match value {
            Some(value) => notes.insert(name, value)?,
            None => notes.delete(name)?,
        }
        self.doc.commit();
        Ok(())
    }

    /// What is kept beside the text under `name` ([`Self::set_note`]).
    #[must_use]
    pub fn note(&self, name: &str) -> Option<String> {
        let value = self.doc.get_map(NOTES).get(name)?.into_value().ok()?;
        value.into_string().ok().map(|s| s.to_string())
    }

    /// Merges edits made elsewhere (another device's copy of this draft).
    ///
    /// # Errors
    /// If the bytes are not a Loro document or update.
    pub fn merge(&mut self, bytes: &[u8]) -> Result<(), loro::LoroError> {
        self.doc.import(bytes)?;
        self.refresh();
        Ok(())
    }

    pub(crate) fn loro(&self) -> &LoroDoc {
        &self.doc
    }

    pub(crate) fn body(&self) -> &LoroText {
        &self.body
    }

    /// Ends the current change (an undo step and a sync unit).
    pub fn commit(&self) {
        self.doc.commit();
    }

    /// The text, every block ending in `\n`, mentions as [`OBJECT`].
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Length in bytes, including the final newline.
    #[must_use]
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// True when the document is one empty paragraph.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text == "\n" && self.line(0).block == Block::Paragraph
    }

    #[must_use]
    pub fn lines(&self) -> &[LineInfo] {
        &self.lines
    }

    /// Line `i`; past the end, an empty paragraph (never seen while the
    /// lines stay non-empty and indexes come from [`Self::line_at`], but it
    /// keeps the lookup total, ADR 038).
    #[must_use]
    pub fn line(&self, i: usize) -> &LineInfo {
        self.lines.get(i).unwrap_or(&NO_LINE)
    }

    /// The line containing byte `pos` (see [`Self::line_at`]).
    #[must_use]
    pub fn line_of(&self, pos: usize) -> &LineInfo {
        self.line(self.line_at(pos))
    }

    /// Lines `range` (by index); none past the end.
    #[must_use]
    pub fn lines_in(&self, range: std::ops::RangeInclusive<usize>) -> &[LineInfo] {
        self.lines.get(range).unwrap_or_default()
    }

    /// The text in byte `range`, each end clamped to the text and moved back
    /// to a character boundary (callers pass positions from this document,
    /// so that only matters if one is wrong: a nearby slice, never a panic).
    #[must_use]
    pub fn slice(&self, range: Range<usize>) -> &str {
        let end = self.text.floor_char_boundary(range.end);
        let start = self.text.floor_char_boundary(range.start).min(end);
        self.text.get(start..end).unwrap_or_default()
    }

    /// The index of the line containing byte `pos` (a newline belongs to the
    /// line it ends).
    #[must_use]
    pub fn line_at(&self, pos: usize) -> usize {
        self.lines
            .iter()
            .position(|l| pos <= l.range.end)
            .unwrap_or(self.lines.len() - 1)
    }

    /// The span containing `pos`, or ending at it.
    fn span_before(&self, pos: usize) -> Option<&Span> {
        let line = self.line_of(pos);
        line.spans
            .iter()
            .rev()
            .find(|s| s.range.start < pos && pos <= s.range.end)
    }

    /// Formatting that text typed at `pos` gets: the formatting just before
    /// it in the same line, without the link (links never grow).
    #[must_use]
    pub fn marks_at(&self, pos: usize) -> Marks {
        match self.span_before(pos) {
            Some(span) if span.mention.is_none() => Marks {
                link: None,
                ..span.marks.clone()
            },
            _ => Marks::default(),
        }
    }

    /// The mention at byte `pos` (its object character starts there).
    #[must_use]
    pub fn mention_at(&self, pos: usize) -> Option<&Mention> {
        let line = self.line_of(pos);
        line.spans
            .iter()
            .find(|s| s.range.start == pos)
            .and_then(|s| s.mention.as_ref())
    }

    // ── editing (callers commit) ────────────────────────────────────────────

    /// Byte `range` in characters (Loro's unmark counts them); `None` if
    /// an end is past the text or inside a character, so a wrong position
    /// from upstream changes nothing rather than formatting elsewhere.
    fn unicode_range(&self, range: Range<usize>) -> Option<Range<usize>> {
        let at = |byte: usize| self.text.get(..byte).map(|s| s.chars().count());
        Some(at(range.start)?..at(range.end)?)
    }

    /// Inserts `text` (no newlines) at `pos` with exactly `marks`.
    pub fn insert_text(&mut self, pos: usize, text: &str, marks: &Marks) {
        let text: String = text
            .chars()
            .filter(|c| !matches!(*c, '\n' | '\r' | OBJECT))
            .collect();
        if text.is_empty() || !self.text.is_char_boundary(pos) {
            return;
        }
        let _ = self.body.insert_utf8(pos, &text);
        self.refresh();
        self.apply_marks(pos..pos + text.len(), marks);
        self.refresh();
    }

    /// Sets exactly `marks` on `range` (inside one line), clearing others.
    fn apply_marks(&mut self, range: Range<usize>, marks: &Marks) {
        if range.is_empty() {
            return;
        }
        let Some(uni) = self.unicode_range(range.clone()) else {
            return;
        };
        for mark in Mark::ALL {
            if marks.has(mark) {
                let _ = self.body.mark_utf8(range.clone(), mark.key(), true);
            } else {
                let _ = self.body.unmark(uni.clone(), mark.key());
            }
        }
        match &marks.link {
            Some(url) => {
                let _ = self.body.mark_utf8(range, key::LINK, url.as_str());
            }
            None => {
                let _ = self.body.unmark(uni.clone(), key::LINK);
            }
        }
        let _ = self.body.unmark(uni, key::MENTION);
    }

    /// Inserts a mention chip at `pos`.
    pub fn insert_mention(&mut self, pos: usize, mention: &Mention) {
        if !self.text.is_char_boundary(pos) {
            return;
        }
        let _ = self.body.insert_utf8(pos, &OBJECT.to_string());
        self.refresh();
        let range = pos..pos + OBJECT.len_utf8();
        self.apply_marks(range.clone(), &Marks::default());
        let _ = self
            .body
            .mark_utf8(range, key::MENTION, mention.encode().as_str());
        self.refresh();
    }

    /// Splits the line at `pos`: both halves keep the line's type.
    pub fn split_line(&mut self, pos: usize) {
        let block = self.line_of(pos).block.clone();
        let _ = self.body.insert_utf8(pos, "\n");
        self.refresh();
        self.write_block(pos, &block);
        self.refresh();
    }

    /// Deletes `range`. When it spans lines, the joined line keeps the type of
    /// the first one (as in every block editor). The final newline is kept.
    pub fn delete(&mut self, range: Range<usize>) {
        let end = range.end.min(self.text.len() - 1);
        if range.start >= end {
            return;
        }
        let first_block = self.line_of(range.start).block.clone();
        let joins = self.slice(range.start..end).contains('\n');
        let _ = self.body.delete_utf8(range.start, end - range.start);
        self.refresh();
        if joins {
            let line = self.line_at(range.start);
            let newline = self.line(line).range.end;
            self.write_block(newline, &first_block);
            self.refresh();
        }
    }

    /// Sets the type of every line touching `range`.
    pub fn set_block(&mut self, range: Range<usize>, block: &Block) {
        let first = self.line_at(range.start);
        let last = self.line_at(range.end);
        let newlines: Vec<usize> = self
            .lines_in(first..=last)
            .iter()
            .map(|l| l.range.end)
            .collect();
        for nl in newlines {
            self.write_block(nl, block);
        }
        self.refresh();
    }

    /// Writes `block` as the marks of the newline at byte `newline`.
    fn write_block(&mut self, newline: usize, block: &Block) {
        let range = newline..newline + 1;
        let Some(uni) = self.unicode_range(range.clone()) else {
            return;
        };
        for k in key::BLOCK {
            let _ = self.body.unmark(uni.clone(), k);
        }
        for k in key::INLINE {
            let _ = self.body.unmark(uni.clone(), k);
        }
        match block {
            Block::Paragraph => {}
            Block::List { kind, indent } => {
                let kind = match kind {
                    ListKind::Bullet => "bullet",
                    ListKind::Ordered => "ordered",
                };
                let _ = self.body.mark_utf8(range.clone(), key::LIST, kind);
                if *indent > 0 {
                    let _ = self.body.mark_utf8(
                        range,
                        key::INDENT,
                        i64::from((*indent).min(MAX_INDENT)),
                    );
                }
            }
            Block::Quote => {
                let _ = self.body.mark_utf8(range, key::QUOTE, true);
            }
            Block::Code { lang } => {
                let _ = self.body.mark_utf8(range, key::CODEBLOCK, lang.as_str());
            }
        }
    }

    /// Turns `mark` on or off over `range` (newlines excluded).
    pub fn set_mark(&mut self, range: Range<usize>, mark: Mark, on: bool) {
        for seg in self.segments(range) {
            if on {
                let _ = self.body.mark_utf8(seg, mark.key(), true);
            } else if let Some(uni) = self.unicode_range(seg) {
                let _ = self.body.unmark(uni, mark.key());
            }
        }
        self.refresh();
    }

    /// Links `range` to `url` (or removes links with `None`).
    pub fn set_link(&mut self, range: Range<usize>, url: Option<&str>) {
        for seg in self.segments(range) {
            match url {
                Some(url) => {
                    let _ = self.body.mark_utf8(seg, key::LINK, url);
                }
                None => {
                    if let Some(uni) = self.unicode_range(seg) {
                        let _ = self.body.unmark(uni, key::LINK);
                    }
                }
            }
        }
        self.refresh();
    }

    /// `range` cut into per-line pieces without newlines.
    fn segments(&self, range: Range<usize>) -> Vec<Range<usize>> {
        self.lines
            .iter()
            .filter_map(|l| {
                let start = range.start.max(l.range.start);
                let end = range.end.min(l.range.end);
                (start < end).then_some(start..end)
            })
            .collect()
    }

    /// True if every character in `range` (newlines excluded) has `mark`.
    #[must_use]
    pub fn all_have(&self, range: Range<usize>, mark: Mark) -> bool {
        let mut any = false;
        for line in &self.lines {
            for span in &line.spans {
                if span.range.end <= range.start || span.range.start >= range.end {
                    continue;
                }
                any = true;
                if !span.marks.has(mark) {
                    return false;
                }
            }
        }
        any
    }

    /// Inserts `fragment` at `pos` (a paste). The first line joins the text
    /// before `pos`, the last joins the text after it; lines in between are
    /// their own blocks. An empty paragraph takes the pasted line's type.
    /// Returns the end of the inserted content.
    pub fn insert_fragment(&mut self, pos: usize, fragment: &Fragment) -> usize {
        let mut at = pos;
        let n = fragment.lines.len();
        for (i, line) in fragment.lines.iter().enumerate() {
            if let Some(prev) = i.checked_sub(1).and_then(|p| fragment.lines.get(p)) {
                // End the previous pasted line with its own type.
                let prev = &prev.block;
                let _ = self.body.insert_utf8(at, "\n");
                self.refresh();
                self.write_block(at, prev);
                self.refresh();
                at += 1;
            }
            for inline in &line.inlines {
                match inline {
                    Inline::Text { text, marks } => {
                        let before = self.text.len();
                        self.insert_text(at, text, marks);
                        at += self.text.len() - before;
                    }
                    Inline::Mention(m) => {
                        self.insert_mention(at, m);
                        at += OBJECT.len_utf8();
                    }
                }
            }
            if i == n - 1 && line.block != Block::Paragraph {
                // The pasted last line's type wins when it brings one.
                let l = self.line_at(at);
                let newline = self.line(l).range.end;
                let current = self.line(l).block.clone();
                if current == Block::Paragraph || n > 1 {
                    self.write_block(newline, &line.block);
                    self.refresh();
                }
            }
        }
        at
    }

    /// `range` as a fragment (for copy and export).
    #[must_use]
    pub fn fragment(&self, range: Range<usize>) -> Fragment {
        let mut lines = Vec::new();
        for info in &self.lines {
            let full = info.range.start..info.range.end + 1;
            if full.end <= range.start || full.start >= range.end {
                continue;
            }
            let mut line = Line::new(info.block.clone());
            for span in &info.spans {
                let start = span.range.start.max(range.start);
                let end = span.range.end.min(range.end);
                if start >= end {
                    continue;
                }
                match &span.mention {
                    Some(m) => line.push_mention(m.clone()),
                    None => line.push_text(self.slice(start..end), &span.marks),
                }
            }
            lines.push(line);
        }
        // A range ending right after a newline does not include the next line.
        Fragment { lines }
    }

    /// The whole document as a fragment.
    #[must_use]
    pub fn to_fragment(&self) -> Fragment {
        self.fragment(0..self.text.len())
    }

    // ── view ────────────────────────────────────────────────────────────────

    /// Re-reads the document after Loro changed it directly (undo, redo).
    pub(crate) fn reload(&mut self) {
        self.refresh();
    }

    /// Rebuilds the plain view from Loro.
    fn refresh(&mut self) {
        self.text = self.body.to_string();
        let mut lines = Vec::new();
        let mut spans: Vec<Span> = Vec::new();
        let mut line_start = 0;
        let mut pos = 0;
        for item in self.body.to_delta() {
            let TextDelta::Insert { insert, attributes } = item else {
                continue;
            };
            let attrs = attributes.unwrap_or_default();
            let get = |k: &str| attrs.get(k);
            let marks = marks_from(&get);
            let mention = get(key::MENTION)
                .and_then(string)
                .and_then(|v| Mention::decode(&v));
            let block = block_from(&get);
            let mut run_start = pos;
            for (i, c) in insert.char_indices() {
                let at = pos + i;
                if c == '\n' {
                    push_span(&mut spans, run_start..at, &marks, None);
                    lines.push(LineInfo {
                        range: line_start..at,
                        block: block.clone(),
                        spans: std::mem::take(&mut spans),
                    });
                    line_start = at + 1;
                    run_start = at + 1;
                } else if c == OBJECT {
                    push_span(&mut spans, run_start..at, &marks, None);
                    let end = at + c.len_utf8();
                    push_span(&mut spans, at..end, &Marks::default(), mention.clone());
                    run_start = end;
                }
            }
            pos += insert.len();
            push_span(&mut spans, run_start..pos, &marks, None);
        }
        if line_start < pos || lines.is_empty() {
            // Defensive: a document always ends with a newline.
            lines.push(LineInfo {
                range: line_start..pos,
                block: Block::Paragraph,
                spans,
            });
        }
        self.lines = lines;
    }
}

fn push_span(spans: &mut Vec<Span>, range: Range<usize>, marks: &Marks, mention: Option<Mention>) {
    if range.is_empty() {
        return;
    }
    if mention.is_none()
        && let Some(last) = spans.last_mut()
        && last.mention.is_none()
        && last.marks == *marks
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    spans.push(Span {
        range,
        marks: marks.clone(),
        mention,
    });
}

fn string(v: &LoroValue) -> Option<String> {
    match v {
        LoroValue::String(s) => Some(s.to_string()),
        _ => None,
    }
}

/// Looks up one attribute of a delta run.
type Get<'a> = &'a dyn Fn(&str) -> Option<&'a LoroValue>;

fn truthy(get: Get<'_>, k: &str) -> bool {
    matches!(get(k), Some(LoroValue::Bool(true)))
}

fn marks_from(get: Get<'_>) -> Marks {
    Marks {
        bold: truthy(get, key::BOLD),
        italic: truthy(get, key::ITALIC),
        strike: truthy(get, key::STRIKE),
        code: truthy(get, key::CODE),
        spoiler: truthy(get, key::SPOILER),
        link: get(key::LINK).and_then(string),
    }
}

fn block_from(get: Get<'_>) -> Block {
    if let Some(kind) = get(key::LIST).and_then(string) {
        let indent = match get(key::INDENT) {
            Some(LoroValue::I64(n)) => {
                u8::try_from((*n).clamp(0, i64::from(MAX_INDENT))).unwrap_or(0)
            }
            _ => 0,
        };
        let kind = if kind == "ordered" {
            ListKind::Ordered
        } else {
            ListKind::Bullet
        };
        return Block::List { kind, indent };
    }
    if truthy(get, key::QUOTE) {
        return Block::Quote;
    }
    if let Some(lang) = get(key::CODEBLOCK).and_then(string) {
        return Block::Code { lang };
    }
    Block::Paragraph
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold)
    }

    #[test]
    fn a_new_document_is_one_empty_paragraph() {
        let d = Document::new();
        assert_eq!(d.text(), "\n");
        assert!(d.is_empty());
        assert_eq!(d.lines().len(), 1);
        assert_eq!(d.lines()[0].range, 0..0);
    }

    #[test]
    fn notes_go_with_the_document_and_are_no_part_of_its_text() {
        let mut d = Document::new();
        d.insert_text(0, "hello", &Marks::default());
        assert_eq!(d.note("reply_to"), None);
        d.set_note("reply_to", Some("m1")).unwrap();
        d.set_note("gone", Some("x")).unwrap();
        d.set_note("gone", None).unwrap();
        let read = Document::import(&d.export().unwrap()).unwrap();
        assert_eq!(read.note("reply_to").as_deref(), Some("m1"));
        assert_eq!(read.note("gone"), None);
        assert_eq!(read.text(), "hello\n");
        assert_eq!(read.to_fragment(), d.to_fragment());
    }

    #[test]
    fn a_wrong_position_changes_nothing_else() {
        // "é" is two bytes: 1 is inside it; 99 is past the end.
        let mut d = Document::new();
        d.insert_text(0, "éa bold", &bold());
        let before = (d.text().to_owned(), d.lines().to_vec());
        for pos in [1, 99] {
            d.insert_text(pos, "x", &Marks::default());
            d.insert_mention(pos, &Mention::user("u1", "Mei"));
            d.set_mark(pos..pos + 3, Mark::Bold, false);
            d.set_link(pos..pos + 3, None);
            assert_eq!((d.text().to_owned(), d.lines().to_vec()), before, "{pos}");
        }
        assert!(d.lines()[0].spans.iter().all(|s| s.marks.bold));
        // Slicing clamps to the text and to character boundaries.
        assert_eq!(d.slice(1..2), "é");
        assert_eq!(d.slice(1..1), "");
        assert_eq!(d.slice(3..99), " bold\n");
    }

    #[test]
    fn text_keeps_exactly_the_marks_it_was_typed_with() {
        let mut d = Document::new();
        d.insert_text(0, "hello", &bold());
        d.insert_text(5, " world", &Marks::default());
        let spans = &d.lines()[0].spans;
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].range, 0..5);
        assert!(spans[0].marks.bold);
        assert!(!spans[1].marks.bold);
        // Typing continues the formatting before the caret, but not links.
        assert!(d.marks_at(5).bold);
        assert!(!d.marks_at(11).bold);
        d.set_link(6..11, Some("https://kizuna.app"));
        assert_eq!(d.marks_at(11).link, None);
    }

    #[test]
    fn lines_carry_their_type_through_splits_and_joins() {
        let mut d = Document::new();
        d.insert_text(0, "onetwo", &Marks::default());
        d.set_block(0..0, &Block::bullet());
        d.split_line(3);
        assert_eq!(d.text(), "one\ntwo\n");
        assert_eq!(d.lines().len(), 2);
        assert!(d.lines().iter().all(|l| l.block == Block::bullet()));
        // Joining keeps the first line's type.
        d.set_block(4..4, &Block::Quote);
        d.delete(3..4);
        assert_eq!(d.text(), "onetwo\n");
        assert_eq!(d.lines()[0].block, Block::bullet());
        // The final newline cannot be deleted.
        d.delete(0..100);
        assert_eq!(d.text(), "\n");
    }

    #[test]
    fn marks_span_lines_without_touching_newlines() {
        let mut d = Document::new();
        d.insert_text(0, "abc", &Marks::default());
        d.split_line(3);
        d.insert_text(4, "def", &Marks::default());
        d.set_mark(1..6, Mark::Italic, true);
        assert!(d.all_have(1..6, Mark::Italic));
        assert!(!d.all_have(0..6, Mark::Italic));
        // Typing at the start of line two is not italic (the mark stopped at
        // the newline) …
        assert!(!d.marks_at(4).italic);
        // … and the newline still has no inline marks: the block is clean.
        assert_eq!(d.lines()[0].block, Block::Paragraph);
        d.set_mark(1..6, Mark::Italic, false);
        assert!(
            d.lines()
                .iter()
                .all(|l| l.spans.iter().all(|s| !s.marks.italic))
        );
    }

    #[test]
    fn mentions_are_single_objects_that_never_grow() {
        let mut d = Document::new();
        d.insert_text(0, "hi ", &Marks::default());
        d.insert_mention(3, &Mention::user("u1", "Mei Chen"));
        let after = 3 + OBJECT.len_utf8();
        d.insert_text(after, "!", &d.marks_at(after));
        assert_eq!(d.mention_at(3).map(|m| m.label.as_str()), Some("Mei Chen"));
        let spans = &d.lines()[0].spans;
        assert_eq!(spans.len(), 3, "{spans:?}");
        assert!(spans[2].mention.is_none());
        assert_eq!(d.to_fragment().plain_text(), "hi @Mei Chen!");
    }

    #[test]
    fn fragments_paste_as_blocks_and_copy_back_out() {
        let mut d = Document::new();
        d.insert_text(0, "AB", &Marks::default());
        let mut f = Fragment::from_plain("x\ny\nz");
        f.lines[1].block = Block::Quote;
        f.lines[0].inlines = vec![Inline::Text {
            text: "x".into(),
            marks: bold(),
        }];
        let end = d.insert_fragment(1, &f);
        assert_eq!(d.text(), "Ax\ny\nzB\n");
        assert_eq!(end, 6);
        assert_eq!(d.lines()[1].block, Block::Quote);
        assert_eq!(d.lines()[2].block, Block::Paragraph);
        let copied = d.fragment(1..6);
        assert_eq!(copied.plain_text(), "x\ny\nz");
        assert!(matches!(&copied.lines[0].inlines[0], Inline::Text { marks, .. } if marks.bold));
        // Round trip through a fresh document.
        let again = Document::from_fragment(&d.to_fragment());
        assert_eq!(again.text(), d.text());
        assert_eq!(again.lines(), d.lines());
    }

    #[test]
    fn drafts_export_import_and_merge_across_devices() {
        let mut laptop = Document::new();
        laptop.insert_text(0, "hello", &Marks::default());
        laptop.commit();
        let saved = laptop.export().unwrap();
        let mut desktop = Document::import(&saved).unwrap();
        assert_eq!(desktop.text(), "hello\n");

        // Both edit offline, then exchange: same result on both.
        laptop.insert_text(5, " world", &Marks::default());
        laptop.commit();
        desktop.set_mark(0..5, Mark::Bold, true);
        desktop.commit();
        let l = laptop.export().unwrap();
        let k = desktop.export().unwrap();
        laptop.merge(&k).unwrap();
        desktop.merge(&l).unwrap();
        assert_eq!(laptop.text(), "hello world\n");
        assert_eq!(laptop.lines(), desktop.lines());
        assert!(laptop.all_have(0..5, Mark::Bold));
    }

    #[test]
    fn two_devices_starting_the_same_draft_merge_into_one_document() {
        let mut a = Document::new();
        let b = Document::new();
        a.merge(&b.export().unwrap()).unwrap();
        assert_eq!(a.text(), "\n", "one shared first newline, not two");
    }
}
