//! Text fields and the rich-text editor (slice 1.4, ADR 026).
//!
//! [`TextEditor`] is one view for every place people type: single-line
//! fields, plain multi-line fields and the Notion-style rich editor behind
//! the composer. The model ([`kizuna_rich_text::Editor`]: a Loro document,
//! input rules, undo, paste) does the editing; this module draws it, maps
//! mouse, keyboard and input-method events onto it, and exposes it to
//! screen readers.
//!
//! Drawing: each block is shaped on its own (wrapped to the width left
//! after its indent), so lists, quotes and code blocks keep their shape.
//! Mentions are drawn as `@label` chips; text an input method is composing
//! is drawn underlined at the caret but is not in the document yet.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, ContentMask, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontStyle, FontWeight, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    LongPressEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role,
    ScrollEvent, ShapedLine, SharedString, StrikethroughStyle, Style, TextAlign, TextRun,
    TouchPhase, UTF16Selection, UnderlineStyle, Window, WrappedLine, accesskit, actions, div, fill,
    font, point, prelude::*, px, relative, size,
};
use kizuna_rich_text::{Block, Config, Editor, ListKind, MAX_INDENT, Marks, Preedit, Unit};

pub mod commands;
pub mod link;
mod menus;

use menus::{BlockDrag, GUTTER, Overlay, Popup};
pub use menus::{MentionOption, MentionSource};

use crate::clipboard;
use crate::focus::{RovingList, Step};
use crate::overlay;
use crate::shortcuts::Shortcut;
use crate::theme::ActiveTheme;
use crate::tokens::{Colors, Elevation, radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Dismiss, OpenContextMenu};

actions!(
    text_editor,
    [
        /// Caret one character left.
        MoveLeft,
        /// Caret one character right.
        MoveRight,
        /// Caret one line up.
        MoveUp,
        /// Caret one line down.
        MoveDown,
        /// Extend the selection one character left.
        SelectLeft,
        /// Extend the selection one character right.
        SelectRight,
        /// Extend the selection one line up.
        SelectUp,
        /// Extend the selection one line down.
        SelectDown,
        /// Caret to the previous word.
        WordLeft,
        /// Caret to the next word.
        WordRight,
        /// Extend the selection to the previous word.
        SelectWordLeft,
        /// Extend the selection to the next word.
        SelectWordRight,
        /// Caret to the start of the line.
        LineStart,
        /// Caret to the end of the line.
        LineEnd,
        /// Extend the selection to the start of the line.
        SelectLineStart,
        /// Extend the selection to the end of the line.
        SelectLineEnd,
        /// Caret to the start of the text.
        DocStart,
        /// Caret to the end of the text.
        DocEnd,
        /// Extend the selection to the start of the text.
        SelectDocStart,
        /// Extend the selection to the end of the text.
        SelectDocEnd,
        /// Delete the character before the caret (or the selection).
        Backspace,
        /// Delete the character after the caret (or the selection).
        Delete,
        /// Delete the word before the caret.
        DeleteWordLeft,
        /// Delete the word after the caret.
        DeleteWordRight,
        /// Delete to the start of the line.
        DeleteToLineStart,
        /// New line, or send in a field that sends on Enter.
        Newline,
        /// Always a new line (never sends).
        SoftNewline,
        /// Nest the list item deeper.
        Indent,
        /// Un-nest the list item.
        Outdent,
        /// Select all text.
        SelectAll,
        /// Copy the selection.
        Copy,
        /// Cut the selection.
        Cut,
        /// Paste, keeping formatting.
        Paste,
        /// Paste as plain text.
        PastePlain,
        /// Undo.
        Undo,
        /// Redo.
        Redo,
        /// Bold.
        Bold,
        /// Italic.
        Italic,
        /// Strikethrough.
        Strikethrough,
        /// Inline code.
        InlineCode,
        /// Spoiler.
        Spoiler,
        /// Bulleted list.
        BulletList,
        /// Numbered list.
        NumberedList,
        /// Quote.
        Quote,
        /// Code block.
        CodeBlock,
        /// Add, edit or remove a link (⌘⇧U; ⌘K is the quick switcher).
        EditLink,
        /// Start a mention (types `@` and opens the picker).
        MentionSomeone,
        /// Move the selected blocks up.
        MoveBlockUp,
        /// Move the selected blocks down.
        MoveBlockDown,
        /// Duplicate the selected blocks.
        DuplicateBlock,
        /// Move focus to the selection toolbar (Alt-F10).
        FocusToolbar
    ]
);

/// Key context of every text editor.
pub const CONTEXT: &str = "Editor";

const MAC: bool = cfg!(target_os = "macos");

/// `mac` on macOS, `other` elsewhere.
const fn keys(mac: &'static str, other: &'static str) -> &'static str {
    if MAC { mac } else { other }
}

/// The editor's shortcuts, all in the [`CONTEXT`] key context.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const EDIT: &str = "Text editing";
    const FORMAT: &str = "Formatting";
    const BLOCKS: &str = "Blocks and menus";
    let c = Some(CONTEXT);
    vec![
        Shortcut::new::<MoveLeft>("editor.left", "Previous character", EDIT, "left", c),
        Shortcut::new::<MoveRight>("editor.right", "Next character", EDIT, "right", c),
        Shortcut::new::<MoveUp>("editor.up", "Line above", EDIT, "up", c),
        Shortcut::new::<MoveDown>("editor.down", "Line below", EDIT, "down", c),
        Shortcut::new::<SelectLeft>(
            "editor.select-left",
            "Select previous character",
            EDIT,
            "shift-left",
            c,
        ),
        Shortcut::new::<SelectRight>(
            "editor.select-right",
            "Select next character",
            EDIT,
            "shift-right",
            c,
        ),
        Shortcut::new::<SelectUp>("editor.select-up", "Select line above", EDIT, "shift-up", c),
        Shortcut::new::<SelectDown>(
            "editor.select-down",
            "Select line below",
            EDIT,
            "shift-down",
            c,
        ),
        Shortcut::new::<WordLeft>(
            "editor.word-left",
            "Previous word",
            EDIT,
            keys("alt-left", "ctrl-left"),
            c,
        ),
        Shortcut::new::<WordRight>(
            "editor.word-right",
            "Next word",
            EDIT,
            keys("alt-right", "ctrl-right"),
            c,
        ),
        Shortcut::new::<SelectWordLeft>(
            "editor.select-word-left",
            "Select previous word",
            EDIT,
            keys("alt-shift-left", "ctrl-shift-left"),
            c,
        ),
        Shortcut::new::<SelectWordRight>(
            "editor.select-word-right",
            "Select next word",
            EDIT,
            keys("alt-shift-right", "ctrl-shift-right"),
            c,
        ),
        Shortcut::new::<LineStart>(
            "editor.line-start",
            "Start of line",
            EDIT,
            keys("cmd-left", "home"),
            c,
        ),
        Shortcut::new::<LineEnd>(
            "editor.line-end",
            "End of line",
            EDIT,
            keys("cmd-right", "end"),
            c,
        ),
        Shortcut::new::<SelectLineStart>(
            "editor.select-line-start",
            "Select to start of line",
            EDIT,
            keys("cmd-shift-left", "shift-home"),
            c,
        ),
        Shortcut::new::<SelectLineEnd>(
            "editor.select-line-end",
            "Select to end of line",
            EDIT,
            keys("cmd-shift-right", "shift-end"),
            c,
        ),
        Shortcut::new::<DocStart>(
            "editor.doc-start",
            "Start of text",
            EDIT,
            keys("cmd-up", "ctrl-home"),
            c,
        ),
        Shortcut::new::<DocEnd>(
            "editor.doc-end",
            "End of text",
            EDIT,
            keys("cmd-down", "ctrl-end"),
            c,
        ),
        Shortcut::new::<SelectDocStart>(
            "editor.select-doc-start",
            "Select to start of text",
            EDIT,
            keys("cmd-shift-up", "ctrl-shift-home"),
            c,
        ),
        Shortcut::new::<SelectDocEnd>(
            "editor.select-doc-end",
            "Select to end of text",
            EDIT,
            keys("cmd-shift-down", "ctrl-shift-end"),
            c,
        ),
        Shortcut::new::<Backspace>(
            "editor.backspace",
            "Delete previous character",
            EDIT,
            "backspace",
            c,
        ),
        Shortcut::new::<Delete>("editor.delete", "Delete next character", EDIT, "delete", c),
        Shortcut::new::<DeleteWordLeft>(
            "editor.delete-word-left",
            "Delete previous word",
            EDIT,
            keys("alt-backspace", "ctrl-backspace"),
            c,
        ),
        Shortcut::new::<DeleteWordRight>(
            "editor.delete-word-right",
            "Delete next word",
            EDIT,
            keys("alt-delete", "ctrl-delete"),
            c,
        ),
        Shortcut::new::<DeleteToLineStart>(
            "editor.delete-line-start",
            "Delete to start of line",
            EDIT,
            keys("cmd-backspace", "ctrl-shift-backspace"),
            c,
        ),
        Shortcut::new::<Newline>("editor.newline", "New line or send", EDIT, "enter", c),
        Shortcut::new::<SoftNewline>("editor.soft-newline", "New line", EDIT, "shift-enter", c),
        Shortcut::new::<Indent>("editor.indent", "Nest list item", EDIT, "tab", c),
        Shortcut::new::<Outdent>("editor.outdent", "Un-nest list item", EDIT, "shift-tab", c),
        Shortcut::new::<SelectAll>("editor.select-all", "Select all", EDIT, "secondary-a", c),
        Shortcut::new::<Copy>("editor.copy", "Copy", EDIT, "secondary-c", c),
        Shortcut::new::<Cut>("editor.cut", "Cut", EDIT, "secondary-x", c),
        Shortcut::new::<Paste>("editor.paste", "Paste", EDIT, "secondary-v", c),
        Shortcut::new::<PastePlain>(
            "editor.paste-plain",
            "Paste as plain text",
            EDIT,
            "secondary-shift-v",
            c,
        ),
        Shortcut::new::<Undo>("editor.undo", "Undo", EDIT, "secondary-z", c),
        Shortcut::new::<Redo>(
            "editor.redo",
            "Redo",
            EDIT,
            keys("cmd-shift-z", "ctrl-y"),
            c,
        ),
        Shortcut::new::<Bold>("editor.bold", "Bold", FORMAT, "secondary-b", c),
        Shortcut::new::<Italic>("editor.italic", "Italic", FORMAT, "secondary-i", c),
        Shortcut::new::<Strikethrough>(
            "editor.strike",
            "Strikethrough",
            FORMAT,
            "secondary-shift-x",
            c,
        ),
        Shortcut::new::<InlineCode>("editor.code", "Inline code", FORMAT, "secondary-e", c),
        Shortcut::new::<Spoiler>("editor.spoiler", "Spoiler", FORMAT, "", c),
        Shortcut::new::<BulletList>(
            "editor.bullet-list",
            "Bulleted list",
            FORMAT,
            "secondary-shift-8",
            c,
        ),
        Shortcut::new::<NumberedList>(
            "editor.numbered-list",
            "Numbered list",
            FORMAT,
            "secondary-shift-7",
            c,
        ),
        Shortcut::new::<Quote>("editor.quote", "Quote", FORMAT, "secondary-shift-9", c),
        Shortcut::new::<CodeBlock>(
            "editor.code-block",
            "Code block",
            FORMAT,
            "secondary-alt-shift-c",
            c,
        ),
        Shortcut::new::<EditLink>(
            "editor.link",
            "Add or edit link",
            FORMAT,
            "secondary-shift-u",
            c,
        ),
        Shortcut::new::<MoveBlockUp>(
            "editor.block-up",
            "Move block up",
            BLOCKS,
            "alt-shift-up",
            c,
        ),
        Shortcut::new::<MoveBlockDown>(
            "editor.block-down",
            "Move block down",
            BLOCKS,
            "alt-shift-down",
            c,
        ),
        Shortcut::new::<DuplicateBlock>(
            "editor.block-duplicate",
            "Duplicate block",
            BLOCKS,
            "secondary-d",
            c,
        ),
        Shortcut::new::<FocusToolbar>(
            "editor.toolbar",
            "Move to the formatting toolbar",
            BLOCKS,
            "alt-f10",
            c,
        ),
    ]
}

/// What a text editor tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEditorEvent {
    /// The text, its formatting or the text being composed changed.
    Changed,
    /// Enter in a single-line field, or in a field that sends on Enter.
    Submit,
}

// ── geometry constants ──────────────────────────────────────────────────────

/// What a secret field shows for each character.
const MASK: &str = "•";

/// Left offset per list level.
const LIST_STEP: f32 = 24.0;
/// Text inset inside a quote (the bar sits in it).
const QUOTE_INSET: f32 = 14.0;
/// Text inset inside a code block.
const CODE_INSET: f32 = 10.0;
/// Width shown for a selected line break.
const NEWLINE_WIDTH: f32 = 6.0;
const CARET_WIDTH: f32 = 2.0;
/// Height of a single-line field (design language §9, Input).
const INPUT_HEIGHT: f32 = 32.0;
/// Gap between a list marker and its text.
const MARKER_GAP: f32 = 6.0;

fn inset(block: &Block) -> Pixels {
    px(match block {
        Block::Paragraph => 0.0,
        Block::List { indent, .. } => LIST_STEP * f32::from(indent + 1),
        Block::Quote => QUOTE_INSET,
        Block::Code { .. } => CODE_INSET,
    })
}

// ── display map ─────────────────────────────────────────────────────────────

/// A piece of a line: document bytes and the display bytes drawn for them.
/// Atomic pieces (mention chips, composed text) are never split.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    doc: Range<usize>,
    disp: Range<usize>,
    atomic: bool,
}

/// Maps document offsets of one line to offsets in its drawn text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DisplayMap {
    pieces: Vec<Piece>,
    doc_end: usize,
    disp_len: usize,
}

impl DisplayMap {
    fn to_display(&self, doc: usize) -> usize {
        for p in &self.pieces {
            if doc < p.doc.end || doc == p.doc.start {
                return if p.atomic {
                    p.disp.start
                } else {
                    p.disp.start + doc.saturating_sub(p.doc.start)
                };
            }
        }
        self.disp_len
    }

    fn to_doc(&self, disp: usize) -> usize {
        for p in &self.pieces {
            if disp < p.disp.end || disp == p.disp.start {
                if !p.atomic {
                    return p.doc.start + disp.saturating_sub(p.disp.start);
                }
                // Inside a chip: the nearer edge.
                let past_half = (disp - p.disp.start) * 2 > p.disp.len();
                return if past_half { p.doc.end } else { p.doc.start };
            }
        }
        self.doc_end
    }
}

// ── building the text to draw ───────────────────────────────────────────────

/// One block, ready to shape.
struct Source {
    doc: Range<usize>,
    block: Block,
    text: SharedString,
    runs: Vec<TextRun>,
    map: DisplayMap,
    marker: Option<(SharedString, TextRun)>,
}

struct Look<'a> {
    base: &'a Font,
    mono: &'a Font,
    c: &'a Colors,
    code_block: bool,
}

impl Look<'_> {
    fn run(&self, len: usize, marks: &Marks, mention: bool, composing: bool) -> TextRun {
        let mut font = if marks.code || self.code_block {
            self.mono.clone()
        } else {
            self.base.clone()
        };
        if mention {
            font.weight = FontWeight::SEMIBOLD;
        } else if marks.bold {
            font.weight = FontWeight::BOLD;
        }
        if marks.italic {
            font.style = FontStyle::Italic;
        }
        let c = self.c;
        let mut color = c.text_primary;
        let mut background = None;
        let mut underline = None;
        if marks.code && !self.code_block {
            background = Some(c.bg_hover);
        }
        if marks.spoiler {
            // The author sees the text; a tint says it is hidden for others.
            background = Some(c.border_subtle);
        }
        if marks.link.is_some() {
            color = c.accent_text;
            underline = Some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            });
        }
        if mention {
            color = c.mention_text;
            background = Some(c.mention_bg);
        }
        if composing {
            underline = Some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            });
        }
        TextRun {
            len,
            font,
            color,
            background_color: background,
            underline,
            strikethrough: marks.strike.then_some(StrikethroughStyle {
                color: Some(color),
                thickness: px(1.0),
            }),
        }
    }
}

#[derive(Default)]
struct LineBuilder {
    text: String,
    runs: Vec<TextRun>,
    map: DisplayMap,
}

impl LineBuilder {
    fn push(&mut self, doc: Range<usize>, shown: &str, run: TextRun, atomic: bool) {
        let start = self.text.len();
        self.text.push_str(shown);
        self.map.pieces.push(Piece {
            doc,
            disp: start..self.text.len(),
            atomic,
        });
        if !shown.is_empty() {
            self.runs.push(run);
        }
    }
}

/// The blocks of `editor` as text to draw, with `preedit` (if any) at its
/// place and mentions as `@label`.
/// A `secret` field draws each character as one `•` (one caret stop each).
fn sources(
    editor: &Editor,
    preedit: Option<&Preedit>,
    base: &Font,
    c: &Colors,
    secret: bool,
) -> Vec<Source> {
    let doc = editor.document();
    let text = doc.text();
    let mono = font(typography::MONO);
    let mut numbers = [0_u32; MAX_INDENT as usize + 1];
    let typing_marks = editor.pending_marks();
    doc.lines()
        .iter()
        .map(|line| {
            let look = Look {
                base,
                mono: &mono,
                c,
                code_block: line.block.is_code(),
            };
            let mut b = LineBuilder::default();
            let mut pending =
                preedit.filter(|p| line.range.contains(&p.at) || p.at == line.range.end);
            let compose = |b: &mut LineBuilder, p: &Preedit| {
                let run = look.run(p.text.len(), &typing_marks, false, true);
                b.push(p.at..p.at, &p.text, run, true);
            };
            for span in &line.spans {
                let mut start = span.range.start;
                if let Some(p) = pending
                    && p.at >= start
                    && p.at < span.range.end
                    && (span.mention.is_none() || p.at == start)
                {
                    if p.at > start {
                        let run = look.run(p.at - start, &span.marks, false, false);
                        b.push(start..p.at, &text[start..p.at], run, false);
                    }
                    compose(&mut b, p);
                    pending = None;
                    start = p.at;
                }
                match &span.mention {
                    Some(m) => {
                        let shown = m.display();
                        let run = look.run(shown.len(), &span.marks, true, false);
                        b.push(span.range.clone(), &shown, run, true);
                    }
                    None if secret => {
                        for (i, ch) in text[start..span.range.end].char_indices() {
                            let at = start + i;
                            let run = look.run(MASK.len(), &span.marks, false, false);
                            b.push(at..at + ch.len_utf8(), MASK, run, true);
                        }
                    }
                    None if start < span.range.end => {
                        let run = look.run(span.range.end - start, &span.marks, false, false);
                        b.push(
                            start..span.range.end,
                            &text[start..span.range.end],
                            run,
                            false,
                        );
                    }
                    None => {}
                }
            }
            if let Some(p) = pending {
                compose(&mut b, p);
            }
            b.map.doc_end = line.range.end;
            b.map.disp_len = b.text.len();
            let marker = marker(&line.block, &mut numbers).map(|m| {
                let run = Look {
                    code_block: false,
                    ..look
                }
                .run(m.len(), &Marks::default(), false, false);
                (
                    SharedString::from(m),
                    TextRun {
                        color: c.text_secondary,
                        ..run
                    },
                )
            });
            Source {
                doc: line.range.clone(),
                block: line.block.clone(),
                text: b.text.into(),
                runs: b.runs,
                map: b.map,
                marker,
            }
        })
        .collect()
}

/// The bullet or number before a list item. `numbers` counts ordered
/// items per level and restarts when the list is interrupted.
fn marker(block: &Block, numbers: &mut [u32; MAX_INDENT as usize + 1]) -> Option<String> {
    let Block::List { kind, indent } = block else {
        *numbers = [0; MAX_INDENT as usize + 1];
        return None;
    };
    let level = usize::from(*indent).min(MAX_INDENT as usize);
    for deeper in numbers.iter_mut().skip(level + 1) {
        *deeper = 0;
    }
    Some(match kind {
        ListKind::Bullet => {
            numbers[level] = 0;
            ["•", "◦", "▪"][level % 3].to_owned()
        }
        ListKind::Ordered => {
            numbers[level] += 1;
            format!("{}.", numbers[level])
        }
    })
}

// ── layout ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Metrics {
    font_size: Pixels,
    line_height: Pixels,
    wrap: bool,
}

/// One block as laid out (positions relative to the editor's origin).
struct LaidLine {
    doc: Range<usize>,
    block: Block,
    top: Pixels,
    left: Pixels,
    wrapped: WrappedLine,
    map: DisplayMap,
    /// Display offsets where each visual row starts (`[0, …]`).
    rows: Vec<usize>,
    marker: Option<ShapedLine>,
}

impl LaidLine {
    fn x(&self, disp: usize) -> Pixels {
        self.wrapped.unwrapped_layout.x_for_index(disp)
    }

    /// The row `disp` is drawn on. At a wrap point the caret belongs to the
    /// end of the earlier row, a selection start to the next row.
    fn row_of(&self, disp: usize, start_of_next: bool) -> usize {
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

    fn row_end(&self, row: usize) -> usize {
        self.rows
            .get(row + 1)
            .copied()
            .unwrap_or(self.wrapped.len())
    }

    /// `disp` as a point (top of its row), relative to the line's text.
    fn point(&self, disp: usize, row: usize, line_height: Pixels) -> Point<Pixels> {
        point(
            self.x(disp) - self.x(self.rows[row]),
            line_height * row as f32,
        )
    }

    fn height(&self, line_height: Pixels) -> Pixels {
        line_height * self.rows.len() as f32
    }
}

struct Laid {
    width: Pixels,
    height: Pixels,
    line_height: Pixels,
    lines: Vec<LaidLine>,
    /// Window position of the editor's text area (set at prepaint).
    origin: Point<Pixels>,
    /// Horizontal scroll of a single-line field.
    scroll_x: Pixels,
    /// Vertical scroll of a field taller than its maximum height.
    scroll_y: Pixels,
    /// Height of the field's text area (less than `height` when it scrolls).
    visible_height: Pixels,
}

fn shape(sources: &[Source], width: Pixels, m: Metrics, window: &Window) -> Laid {
    let mut top = px(0.0);
    let mut lines = Vec::with_capacity(sources.len());
    for s in sources {
        let left = inset(&s.block);
        let wrap_width = m.wrap.then(|| {
            let right = if s.block.is_code() {
                px(CODE_INSET)
            } else {
                px(0.0)
            };
            (width - left - right).max(px(24.0))
        });
        let wrapped = window
            .text_system()
            .shape_text(s.text.clone(), m.font_size, &s.runs, wrap_width, None)
            .ok()
            .and_then(|mut lines| (!lines.is_empty()).then(|| lines.remove(0)))
            .unwrap_or_default();
        let mut rows = vec![0];
        for boundary in wrapped.wrap_boundaries() {
            let run = &wrapped.runs()[boundary.run_ix];
            rows.push(run.glyphs[boundary.glyph_ix].index);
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
        lines,
        origin: Point::default(),
        scroll_x: px(0.0),
        scroll_y: px(0.0),
        visible_height: px(0.0),
    }
}

impl Laid {
    fn line_of(&self, doc: usize) -> Option<&LaidLine> {
        self.lines
            .iter()
            .find(|l| l.doc.start <= doc && doc <= l.doc.end)
    }

    /// The caret position for document offset `doc` (top of its row,
    /// relative to the editor's text origin).
    fn point_for(&self, doc: usize) -> Option<Point<Pixels>> {
        let line = self.line_of(doc)?;
        Some(self.point_for_display(line, line.map.to_display(doc)))
    }

    fn point_for_display(&self, line: &LaidLine, disp: usize) -> Point<Pixels> {
        let row = line.row_of(disp, false);
        let p = line.point(disp, row, self.line_height);
        point(line.left + p.x, line.top + p.y)
    }

    /// The document offset nearest to `p` (relative to the text origin).
    fn index_for(&self, p: Point<Pixels>) -> usize {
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
        let y = (p.y - line.top).clamp(px(0.0), line.height(lh) - px(1.0));
        let x = (p.x - line.left).max(px(0.0));
        let disp = line
            .wrapped
            .closest_index_for_position(point(x, y), lh)
            .unwrap_or_else(|i| i);
        line.map.to_doc(disp)
    }

    /// Start (or end) of the visual row holding `doc`.
    fn row_edge(&self, doc: usize, end: bool) -> Option<usize> {
        let line = self.line_of(doc)?;
        let row = line.row_of(line.map.to_display(doc), false);
        let disp = if end {
            line.row_end(row)
        } else {
            line.rows[row]
        };
        Some(line.map.to_doc(disp))
    }

    /// Rectangles covering `range` (relative to the text origin). A selected
    /// line break shows as a little extra width at the end of its line.
    fn selection_rects(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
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
                px(NEWLINE_WIDTH)
            } else {
                px(0.0)
            };
            if a == b && newline == px(0.0) {
                continue;
            }
            let (da, db) = (line.map.to_display(a), line.map.to_display(b));
            let (ra, rb) = (
                line.row_of(da, true),
                line.row_of(db, false).max(line.row_of(da, true)),
            );
            for row in ra..=rb {
                let row_start = line.x(line.rows[row]);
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
                    size((x1 - x0).max(px(1.0)), lh),
                ));
            }
        }
        rects
    }
}

// ── the view ────────────────────────────────────────────────────────────────

/// A text field or rich-text editor. Create one with [`TextEditor::single_line`],
/// [`TextEditor::multi_line`] or [`TextEditor::rich`].
pub struct TextEditor {
    editor: Editor,
    focus: FocusHandle,
    label: SharedString,
    placeholder: SharedString,
    submit_on_enter: bool,
    min_lines: f32,
    layout: Option<Rc<Laid>>,
    /// Horizontal position kept while moving up and down.
    goal_x: Option<Pixels>,
    /// While dragging: the range the press selected (a point, word or line).
    drag: Option<Range<usize>>,
    scroll_x: Pixels,
    scroll_y: Pixels,
    /// Scroll to the caret at the next paint (after typing or moving it,
    /// not after the wheel scrolled the text).
    follow_caret: bool,
    /// Tallest the field grows, as a share of the window's height, before
    /// it scrolls inside.
    max_height: Option<f32>,
    /// The `/` or `@` list, while the caret is in a trigger.
    popup: Option<Popup>,
    /// Start of a trigger whose list was closed with Esc.
    dismissed: Option<usize>,
    mentions: Option<Rc<dyn MentionSource>>,
    /// Single-line: ↑ ↓ go to the view around (a combobox's list).
    pass_arrows: bool,
    /// A context menu, block menu or link dialog (has focus while open).
    overlay: Option<Overlay>,
    /// The selection toolbar's buttons.
    toolbar: RovingList,
    /// The block under the mouse (its handle shows).
    hover_line: Option<usize>,
    block_drag: Option<BlockDrag>,
    /// Where the open `/` or `@` list and the open menu or dialog stack
    /// among overlays (0: none open).
    popup_z: usize,
    overlay_z: usize,
    toolbar_z: usize,
    /// What is wrong with the value (shown under the field, announced).
    error: Option<SharedString>,
    /// Greyed out, skipped by Tab, not editable.
    disabled: bool,
    /// No border, fill or focus glow of its own: the view around it draws
    /// the frame (the message composer's card).
    frameless: bool,
    /// Masked, unreadable by screen readers, never copied (a token or key).
    secret: bool,
}

impl EventEmitter<TextEditorEvent> for TextEditor {}

impl Focusable for TextEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextEditor {
    /// An editor with `config`; `label` is its accessible name.
    pub fn new(config: Config, label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::new(config),
            focus: cx.focus_handle().tab_stop(true),
            label: label.into(),
            placeholder: SharedString::default(),
            submit_on_enter: false,
            min_lines: 1.0,
            layout: None,
            goal_x: None,
            drag: None,
            scroll_x: px(0.0),
            scroll_y: px(0.0),
            follow_caret: false,
            max_height: None,
            popup: None,
            dismissed: None,
            mentions: None,
            pass_arrows: false,
            overlay: None,
            toolbar: RovingList::new(
                commands::id::TOOLBAR.iter().map(|&i| i.into()).collect(),
                false,
                cx,
            ),
            hover_line: None,
            block_drag: None,
            popup_z: 0,
            overlay_z: 0,
            toolbar_z: 0,
            error: None,
            disabled: false,
            frameless: false,
            secret: false,
        }
    }

    /// A one-line field (search, names). Enter submits.
    pub fn single_line(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Config::SINGLE_LINE, label, cx)
    }

    /// A one-line secret (a token or key): each character shows as `•`, screen
    /// readers hear it as a password field without its text, and it can't
    /// be copied or cut. Enter submits.
    pub fn secret(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new(Config::SINGLE_LINE, label, cx);
        field.secret = true;
        field
    }

    /// Plain text over several lines (descriptions, notes).
    pub fn multi_line(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Config::MULTI_LINE, label, cx).min_lines(3.0)
    }

    /// The rich-text editor: formatting, lists, quotes, code, mentions.
    /// Grows to 40 % of the window, then scrolls inside.
    pub fn rich(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Config::RICH, label, cx)
            .min_lines(3.0)
            .max_height(0.4)
    }

    /// Tallest the field grows, as a share of the window's height; past it
    /// the text scrolls inside and the caret stays in view.
    #[must_use]
    pub fn max_height(mut self, fraction: f32) -> Self {
        self.max_height = Some(fraction.clamp(0.1, 1.0));
        self
    }

    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A single-line field whose ↑ ↓ move through a list beside it (a
    /// combobox): `MoveUp` / `MoveDown` reach the views around it.
    #[must_use]
    pub fn pass_arrows(mut self) -> Self {
        self.pass_arrows = true;
        self
    }

    /// Changes the placeholder (the composer names the conversation).
    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        if self.placeholder != text {
            self.placeholder = text;
            cx.notify();
        }
    }

    /// Enter sends ([`TextEditorEvent::Submit`]) except in lists and code
    /// blocks; Shift-Enter always starts a new line (the composer).
    #[must_use]
    pub fn submit_on_enter(mut self, on: bool) -> Self {
        self.submit_on_enter = on;
        self
    }

    /// Shows `error` under the field (`danger` border, `danger.text`
    /// message, announced to screen readers), or clears it.
    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }

    #[must_use]
    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// Greys the field out (40 %, `not-allowed`): not editable, skipped by
    /// Tab, announced as unavailable. Focus inside it moves on.
    pub fn set_disabled(&mut self, disabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        if disabled && self.focus.contains_focused(window, cx) {
            window.focus_next(cx);
        }
        self.popup = None;
        self.overlay = None;
        cx.notify();
    }

    /// Draws no frame of its own (border, fill, focus glow): for an editor
    /// inside a card that frames it, and shows its focus (the composer).
    #[must_use]
    pub fn frameless(mut self) -> Self {
        self.frameless = true;
        self
    }

    /// Starts disabled (see [`Self::set_disabled`]).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// Height in lines when (nearly) empty.
    #[must_use]
    pub fn min_lines(mut self, lines: f32) -> Self {
        self.min_lines = lines.max(1.0);
        self
    }

    #[must_use]
    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Changes the model directly (tests, commands such as a mention
    /// picker); notifies and emits [`TextEditorEvent::Changed`] as needed.
    pub fn update_editor<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Editor) -> R,
    ) -> R {
        let before = self.editor.version();
        let out = f(&mut self.editor);
        self.follow_caret = true;
        if self.editor.version() != before {
            cx.emit(TextEditorEvent::Changed);
        }
        self.sync_popup(cx);
        cx.notify();
        out
    }

    #[must_use]
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    // ── applying changes ────────────────────────────────────────────────

    /// Runs `f`, then tells the platform, the owner and GPUI what changed.
    fn apply<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        keep_goal: bool,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let (version, sel) = (self.editor.version(), self.editor.selection());
        let out = f(self);
        self.follow_caret = true;
        if !keep_goal {
            self.goal_x = None;
        }
        if self.editor.version() != version {
            cx.emit(TextEditorEvent::Changed);
            window.notify_text_input_changed(&self.focus);
        } else if self.editor.selection() != sel {
            window.notify_text_selection_changed(&self.focus);
        }
        self.sync_popup(cx);
        cx.notify();
        out
    }

    fn step(
        &mut self,
        unit: Unit,
        forward: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply(window, cx, false, |this| {
            this.editor.move_by(unit, forward, extend)
        });
    }

    fn row_edge(&mut self, end: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.editor.selection().head;
        let to = self
            .layout
            .as_ref()
            .filter(|_| self.editor.config().multiline)
            .and_then(|l| l.row_edge(head, end));
        self.apply(window, cx, false, |this| match to {
            Some(to) => this.editor.move_to(to, extend),
            None => this.editor.move_by(Unit::Line, end, extend),
        });
    }

    fn vertical(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !extend && self.popup_step(if down { Step::Next } else { Step::Prev }, cx) {
            return;
        }
        if !self.editor.config().multiline {
            if self.pass_arrows && !extend {
                // A combobox's field: its list takes ↑ ↓.
                cx.propagate();
                return;
            }
            self.step(Unit::Document, down, extend, window, cx);
            return;
        }
        let sel = self.editor.selection();
        let from = if !extend && !sel.is_empty() {
            if down {
                sel.range().end
            } else {
                sel.range().start
            }
        } else {
            sel.head
        };
        let end = self.editor.document().len() - 1;
        let target = self.layout.clone().and_then(|laid| {
            let p = laid.point_for(from)?;
            let x = self.goal_x.unwrap_or(p.x);
            let lh = laid.line_height;
            let y = if down { p.y + lh * 1.5 } else { p.y - lh * 0.5 };
            let to = if y < px(0.0) {
                0
            } else if y >= laid.height {
                end
            } else {
                laid.index_for(point(x, y))
            };
            Some((to, x))
        });
        self.apply(window, cx, true, |this| match target {
            Some((to, x)) => {
                this.editor.move_to(to, extend);
                this.goal_x = Some(x);
            }
            None => this.editor.move_by(Unit::Line, down, extend),
        });
    }

    fn delete(&mut self, unit: Unit, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.apply(window, cx, false, |this| this.editor.delete(unit, forward));
    }

    fn enter(&mut self, soft: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !soft && self.popup_pick(None, window, cx) {
            return;
        }
        let config = self.editor.config();
        let keeps_lines = matches!(
            self.editor.block_at_caret(),
            Block::List { .. } | Block::Code { .. }
        );
        if !config.multiline || (self.submit_on_enter && !soft && !keeps_lines) {
            cx.emit(TextEditorEvent::Submit);
            return;
        }
        self.apply(window, cx, false, |this| this.editor.newline());
    }

    fn indent(&mut self, deeper: bool, window: &mut Window, cx: &mut Context<Self>) {
        if deeper && self.popup_pick(None, window, cx) {
            return;
        }
        if !self.apply(window, cx, false, |this| this.editor.indent(deeper)) {
            // Not in a list or code block: Tab moves focus as everywhere else (never a
            // keyboard trap, and never a typed tab character).
            if deeper {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if self.secret {
            return;
        }
        if let Some(clip) = self.editor.copy_clip() {
            clipboard::write(&clip, cx);
        }
    }

    fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.secret {
            return;
        }
        if let Some(clip) = self.apply(window, cx, false, |this| this.editor.cut_clip()) {
            clipboard::write(&clip, cx);
        }
    }

    fn paste(&mut self, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let clip = clipboard::read(cx);
        if clip.is_empty() {
            return;
        }
        self.apply(window, cx, false, |this| {
            this.editor.paste_clip(&clip, plain)
        });
    }

    fn format(&mut self, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor)) {
        self.apply(window, cx, false, |this| f(&mut this.editor));
    }

    // ── mouse ───────────────────────────────────────────────────────────

    fn index_at(&self, position: Point<Pixels>) -> Option<usize> {
        let laid = self.layout.as_ref()?;
        let local = position - laid.origin + point(laid.scroll_x, laid.scroll_y);
        Some(laid.index_for(local))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if Self::is_context_click(event) {
            window.prevent_default();
            cx.stop_propagation();
            self.context_menu_at(event.position, window, cx);
            return;
        }
        window.focus(&self.focus, cx);
        let Some(pos) = self.index_at(event.position) else {
            return;
        };
        self.apply(window, cx, false, |this| {
            match event.click_count {
                2 => this.editor.select_word_at(pos),
                n if n >= 3 => this.editor.select_line_at(pos),
                _ => this.editor.move_to(pos, event.modifiers.shift),
            }
            let sel = this.editor.selection();
            this.drag = Some(if event.click_count >= 2 {
                sel.range()
            } else {
                sel.anchor..sel.anchor
            });
        });
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag_block(event.position, cx) {
            return;
        }
        let Some(anchor) = self.drag.clone() else {
            if self.editor.config().rich {
                let line = self.line_at_y(event.position.y).map(|(line, _)| line);
                if line != self.hover_line {
                    self.hover_line = line;
                    cx.notify();
                }
            }
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let Some(pos) = self.index_at(event.position) else {
            return;
        };
        self.apply(window, cx, false, |this| {
            if pos < anchor.start {
                this.editor.select(anchor.end, pos);
            } else {
                this.editor.select(anchor.start, pos.max(anchor.end));
            }
        });
    }

    /// The wheel over a field taller than its box scrolls the field and
    /// nothing else, even at its top or bottom (a swipe and its momentum
    /// never carry on into the page). A field that fits lets it through.
    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(laid) = self.layout.as_ref() else {
            return;
        };
        let max = (laid.height - laid.visible_height).max(px(0.0));
        if max <= px(0.0) {
            return;
        }
        cx.stop_propagation();
        let dy = event.delta.pixel_delta(laid.line_height).y;
        let to = (self.scroll_y - dy).max(px(0.0)).min(max);
        if to != self.scroll_y {
            self.scroll_y = to;
            self.follow_caret = false;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.finish_block_drag(event.position, window, cx) {
            return;
        }
        if self.drag.take().is_some() {
            // The selection toolbar waits for the drag to end.
            cx.notify();
        }
    }

    // ── input method (UTF-16, over the text plus the composition) ────────

    /// What the input method sees: the text with the composition at its place.
    fn input_text(&self) -> String {
        let text = self.editor.text();
        match self.editor.preedit() {
            Some(p) => {
                let at = p.at.min(text.len());
                format!("{}{}{}", &text[..at], p.text, &text[at..])
            }
            None => text.to_owned(),
        }
    }

    fn input_to_doc(&self, offset: usize) -> usize {
        match self.editor.preedit() {
            Some(p) if offset >= p.at + p.text.len() => offset - p.text.len(),
            Some(p) if offset > p.at => p.at,
            _ => offset,
        }
    }

    fn doc_to_input(&self, doc: usize) -> usize {
        match self.editor.preedit() {
            Some(p) if doc > p.at => doc + p.text.len(),
            _ => doc,
        }
    }

    fn doc_range(&self, utf16: &Range<usize>) -> Range<usize> {
        let input = self.input_text();
        self.input_to_doc(utf16_to_utf8(&input, utf16.start))
            ..self.input_to_doc(utf16_to_utf8(&input, utf16.end))
    }

    /// Where input offset `offset` is drawn, relative to the text origin.
    fn input_point(&self, offset: usize) -> Option<Point<Pixels>> {
        let laid = self.layout.as_ref()?;
        if let Some(p) = self.editor.preedit()
            && (p.at..=p.at + p.text.len()).contains(&offset)
        {
            let line = laid.line_of(p.at)?;
            let disp = line.map.to_display(p.at) + (offset - p.at);
            return Some(laid.point_for_display(line, disp));
        }
        laid.point_for(self.input_to_doc(offset))
    }

    // ── accessibility ───────────────────────────────────────────────────

    /// One text run per line as a screen reader reads it (mentions as
    /// `@label`, a line break ending every line but the last), and the
    /// selection as `(line, character)` pairs.
    fn a11y_runs(&self) -> (Vec<String>, A11ySelection) {
        let doc = self.editor.document();
        let text = doc.text();
        let lines = doc.lines();
        let position = |pos: usize| {
            let i = doc.line_at(pos);
            let line = &lines[i];
            let mut chars = 0;
            for span in &line.spans {
                if pos <= span.range.start {
                    break;
                }
                chars += match &span.mention {
                    Some(m) => m.display().chars().count(),
                    None => text[span.range.start..pos.min(span.range.end)]
                        .chars()
                        .count(),
                };
            }
            (i, chars)
        };
        let runs = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let mut s = String::new();
                for span in &line.spans {
                    match &span.mention {
                        Some(m) => s.push_str(&m.display()),
                        None if self.secret => {
                            s.push_str(&MASK.repeat(text[span.range.clone()].chars().count()));
                        }
                        None => s.push_str(&text[span.range.clone()]),
                    }
                }
                if i + 1 < lines.len() {
                    s.push('\n');
                }
                s
            })
            .collect();
        let sel = self.editor.selection();
        (runs, (position(sel.anchor), position(sel.head)))
    }
}

/// Selection anchor and focus as `(line, character)` for screen readers.
type A11ySelection = ((usize, usize), (usize, usize));

fn utf16_to_utf8(s: &str, utf16: usize) -> usize {
    let mut count = 0;
    for (i, c) in s.char_indices() {
        if count >= utf16 {
            return i;
        }
        count += c.len_utf16();
    }
    s.len()
}

fn utf8_to_utf16(s: &str, utf8: usize) -> usize {
    s.char_indices()
        .take_while(|(i, _)| *i < utf8)
        .map(|(_, c)| c.len_utf16())
        .sum()
}

/// The text runs and selection of an editor, as synthetic accessibility nodes.
fn a11y_children(
    builder: &mut gpui::A11ySubtreeBuilder,
    runs: Vec<String>,
    (anchor, focus): A11ySelection,
) {
    let ids: Vec<accesskit::NodeId> = runs
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let id = builder.synthetic_node_id(i);
            let mut node = accesskit::Node::new(Role::TextRun);
            node.set_character_lengths(
                text.chars()
                    .map(|c| u8::try_from(c.len_utf8()).unwrap_or(4))
                    .collect::<Vec<u8>>(),
            );
            node.set_value(text);
            builder.push_child(id, node);
            id
        })
        .collect();
    let at = |(line, character_index): (usize, usize)| {
        ids.get(line).map(|&node| accesskit::TextPosition {
            node,
            character_index,
        })
    };
    if let (Some(anchor), Some(focus)) = (at(anchor), at(focus)) {
        builder
            .parent_node()
            .set_text_selection(accesskit::TextSelection { anchor, focus });
    }
}

impl EntityInputHandler for TextEditor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let input = self.input_text();
        let start = utf16_to_utf8(&input, range.start);
        let end = utf16_to_utf8(&input, range.end).max(start);
        adjusted.replace(utf8_to_utf16(&input, start)..utf8_to_utf16(&input, end));
        Some(input[start..end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let input = self.input_text();
        if let Some(p) = self.editor.preedit() {
            return Some(UTF16Selection {
                range: utf8_to_utf16(&input, p.at + p.selected.start)
                    ..utf8_to_utf16(&input, p.at + p.selected.end),
                reversed: false,
            });
        }
        let sel = self.editor.selection();
        let r = sel.range();
        Some(UTF16Selection {
            range: utf8_to_utf16(&input, r.start)..utf8_to_utf16(&input, r.end),
            reversed: sel.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let p = self.editor.preedit()?;
        let input = self.input_text();
        Some(utf8_to_utf16(&input, p.at)..utf8_to_utf16(&input, p.at + p.text.len()))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.editor.preedit().map(|p| p.text.clone()) {
            self.apply(window, cx, false, |this| this.editor.commit_preedit(&text));
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.doc_range(&r));
        self.apply(window, cx, false, |this| {
            if this.editor.preedit().is_some() {
                this.editor.commit_preedit(text);
                return;
            }
            if let Some(r) = range {
                this.editor.select(r.start, r.end);
            }
            this.editor.insert_text(text);
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.doc_range(&r));
        let selected = selected.map(|r| utf16_to_utf8(text, r.start)..utf16_to_utf8(text, r.end));
        self.apply(window, cx, false, |this| {
            if this.editor.preedit().is_none()
                && let Some(r) = range
            {
                this.editor.select(r.start, r.end);
            }
            this.editor.set_preedit(text, selected);
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let input = self.input_text();
        let laid = self.layout.as_ref()?;
        let lh = laid.line_height;
        let scroll = point(laid.scroll_x, laid.scroll_y);
        let start = self.input_point(utf16_to_utf8(&input, range.start))?;
        let end = self
            .input_point(utf16_to_utf8(&input, range.end))
            .unwrap_or(start);
        let width = if end.y == start.y {
            end.x - start.x
        } else {
            px(1.0)
        };
        Some(Bounds::new(
            element_bounds.origin + start - scroll,
            size(width.max(px(1.0)), lh),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let doc = self.index_at(position)?;
        Some(utf8_to_utf16(&self.input_text(), self.doc_to_input(doc)))
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.preedit().is_some() {
            return;
        }
        let r = self.doc_range(&range);
        self.apply(window, cx, false, |this| this.editor.select(r.start, r.end));
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.input_text().encode_utf16().count())
    }
}

impl Render for TextEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        if !focused {
            self.popup = None;
        }
        let handles = self.render_handle(cx);
        // Each list, menu or dialog stacks over every overlay opened before
        // it (one inside a dialog sits over the dialog).
        self.popup_z = match (self.popup.is_some(), self.popup_z) {
            (false, _) => 0,
            (true, 0) => overlay::next_z(cx),
            (true, z) => z,
        };
        self.overlay_z = match (self.overlay.is_some(), self.overlay_z) {
            (false, _) => 0,
            (true, 0) => overlay::next_z(cx),
            (true, z) => z,
        };
        let popup = self.render_popup(cx);
        let toolbar = self.render_toolbar(window, cx);
        let overlay = self.render_overlay();
        let popup_a11y = self.popup_a11y();
        let theme = cx.theme();
        let c = theme.colors;
        let config = self.editor.config();
        // Design language §9: inputs are 32 px with `radius.md` and take the
        // inset focus ring (no container can clip it); the rich editor (the
        // composer) uses `radius.lg`, glows and lifts when focused.
        let focus_shadow = if config.rich {
            let mut glow = theme.shadow(Elevation::FocusGlow);
            glow.extend(theme.shadow(Elevation::Lifted));
            glow
        } else {
            theme.shadow(Elevation::FocusRing)
        };
        let role = if self.secret {
            Role::PasswordInput
        } else if self.editor.config().multiline {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        let (runs, selection) = self.a11y_runs();
        let (disabled, invalid) = (self.disabled, self.error.is_some());
        let error_line = self.error.clone().map(|error| {
            div()
                .id("text-editor-error")
                .role(Role::Alert)
                .aria_label(error.clone())
                .flex()
                .items_center()
                .gap(px(space::S1_5))
                .pt(px(space::S1))
                .type_style(&typography::SMALL)
                .text_color(c.danger_text)
                .child(crate::icon::icon(crate::icon::Icon::CircleAlert, c.danger))
                .child(error)
        });
        crate::focus::name_with(&self.focus, || format!("field:{}", self.label), cx);
        let editor = div()
            .id("text-editor")
            .key_context(CONTEXT)
            .when(!disabled, |d| d.track_focus(&self.focus))
            .role(role)
            .aria_label(self.label.clone())
            .when_some(self.error.clone(), |d, error| d.aria_description(error))
            .aria_value(SharedString::from(if self.secret {
                MASK.repeat(self.editor.plain_text().chars().count())
            } else {
                self.editor.plain_text()
            }))
            .when(!self.placeholder.is_empty(), |d| {
                d.aria_placeholder(self.placeholder.clone())
            })
            .a11y_synthetic_children(move |builder| {
                let node = builder.parent_node();
                if disabled {
                    node.set_disabled();
                }
                if invalid {
                    node.set_invalid(gpui::accesskit::Invalid::True);
                }
                a11y_children(builder, runs, selection);
                menus::a11y_popup(builder, popup_a11y.as_ref(), config.rich);
            })
            .on_action(
                cx.listener(|t, _: &MoveLeft, w, cx| t.step(Unit::Grapheme, false, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &MoveRight, w, cx| t.step(Unit::Grapheme, true, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &SelectLeft, w, cx| t.step(Unit::Grapheme, false, true, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &SelectRight, w, cx| t.step(Unit::Grapheme, true, true, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &WordLeft, w, cx| t.step(Unit::Word, false, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &WordRight, w, cx| t.step(Unit::Word, true, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &SelectWordLeft, w, cx| t.step(Unit::Word, false, true, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &SelectWordRight, w, cx| t.step(Unit::Word, true, true, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &DocStart, w, cx| t.step(Unit::Document, false, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &DocEnd, w, cx| t.step(Unit::Document, true, false, w, cx)),
            )
            .on_action(cx.listener(|t, _: &SelectDocStart, w, cx| {
                t.step(Unit::Document, false, true, w, cx)
            }))
            .on_action(
                cx.listener(|t, _: &SelectDocEnd, w, cx| t.step(Unit::Document, true, true, w, cx)),
            )
            .on_action(cx.listener(|t, _: &LineStart, w, cx| t.row_edge(false, false, w, cx)))
            .on_action(cx.listener(|t, _: &LineEnd, w, cx| t.row_edge(true, false, w, cx)))
            .on_action(cx.listener(|t, _: &SelectLineStart, w, cx| t.row_edge(false, true, w, cx)))
            .on_action(cx.listener(|t, _: &SelectLineEnd, w, cx| t.row_edge(true, true, w, cx)))
            .on_action(cx.listener(|t, _: &MoveUp, w, cx| t.vertical(false, false, w, cx)))
            .on_action(cx.listener(|t, _: &MoveDown, w, cx| t.vertical(true, false, w, cx)))
            .on_action(cx.listener(|t, _: &SelectUp, w, cx| t.vertical(false, true, w, cx)))
            .on_action(cx.listener(|t, _: &SelectDown, w, cx| t.vertical(true, true, w, cx)))
            .on_action(
                cx.listener(|t, _: &Backspace, w, cx| t.delete(Unit::Grapheme, false, w, cx)),
            )
            .on_action(cx.listener(|t, _: &Delete, w, cx| t.delete(Unit::Grapheme, true, w, cx)))
            .on_action(
                cx.listener(|t, _: &DeleteWordLeft, w, cx| t.delete(Unit::Word, false, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &DeleteWordRight, w, cx| t.delete(Unit::Word, true, w, cx)),
            )
            .on_action(
                cx.listener(|t, _: &DeleteToLineStart, w, cx| t.delete(Unit::Line, false, w, cx)),
            )
            .on_action(cx.listener(|t, _: &Newline, w, cx| t.enter(false, w, cx)))
            .on_action(cx.listener(|t, _: &SoftNewline, w, cx| t.enter(true, w, cx)))
            .on_action(cx.listener(|t, _: &Indent, w, cx| t.indent(true, w, cx)))
            .on_action(cx.listener(|t, _: &Outdent, w, cx| t.indent(false, w, cx)))
            .on_action(cx.listener(|t, _: &SelectAll, w, cx| t.format(w, cx, Editor::select_all)))
            .on_action(cx.listener(|t, _: &Copy, _, cx| t.copy(cx)))
            .on_action(cx.listener(|t, _: &Cut, w, cx| t.cut(w, cx)))
            .on_action(cx.listener(|t, _: &Paste, w, cx| t.paste(false, w, cx)))
            .on_action(cx.listener(|t, _: &PastePlain, w, cx| t.paste(true, w, cx)))
            .on_action(cx.listener(|t, _: &Undo, w, cx| {
                t.format(w, cx, |e| {
                    e.undo();
                })
            }))
            .on_action(cx.listener(|t, _: &Redo, w, cx| {
                t.format(w, cx, |e| {
                    e.redo();
                })
            }))
            .on_action(cx.listener(|t, _: &Bold, w, cx| {
                t.format(w, cx, |e| e.toggle_mark(kizuna_rich_text::Mark::Bold))
            }))
            .on_action(cx.listener(|t, _: &Italic, w, cx| {
                t.format(w, cx, |e| e.toggle_mark(kizuna_rich_text::Mark::Italic))
            }))
            .on_action(cx.listener(|t, _: &Strikethrough, w, cx| {
                t.format(w, cx, |e| e.toggle_mark(kizuna_rich_text::Mark::Strike))
            }))
            .on_action(cx.listener(|t, _: &InlineCode, w, cx| {
                t.format(w, cx, |e| e.toggle_mark(kizuna_rich_text::Mark::Code))
            }))
            .on_action(cx.listener(|t, _: &Spoiler, w, cx| {
                t.format(w, cx, |e| e.toggle_mark(kizuna_rich_text::Mark::Spoiler))
            }))
            .on_action(cx.listener(|t, _: &BulletList, w, cx| {
                t.format(w, cx, |e| e.toggle_block(&Block::bullet()))
            }))
            .on_action(cx.listener(|t, _: &NumberedList, w, cx| {
                t.format(w, cx, |e| e.toggle_block(&Block::ordered()))
            }))
            .on_action(
                cx.listener(|t, _: &Quote, w, cx| {
                    t.format(w, cx, |e| e.toggle_block(&Block::Quote))
                }),
            )
            .on_action(cx.listener(|t, _: &CodeBlock, w, cx| {
                t.format(w, cx, |e| e.toggle_block(&Block::code()))
            }))
            .on_action(cx.listener(|t, _: &Dismiss, _, cx| {
                if !t.popup_dismiss(cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|t, _: &EditLink, w, cx| t.open_link_dialog(w, cx)))
            .on_action(cx.listener(|t, _: &MentionSomeone, w, cx| t.mention_someone(w, cx)))
            .on_action(cx.listener(|t, _: &MoveBlockUp, w, cx| {
                t.format(w, cx, |e| {
                    e.move_blocks(false);
                })
            }))
            .on_action(cx.listener(|t, _: &MoveBlockDown, w, cx| {
                t.format(w, cx, |e| {
                    e.move_blocks(true);
                })
            }))
            .on_action(
                cx.listener(|t, _: &DuplicateBlock, w, cx| {
                    t.format(w, cx, Editor::duplicate_blocks)
                }),
            )
            .on_action(cx.listener(|t, _: &OpenContextMenu, w, cx| t.context_menu_at_caret(w, cx)))
            .on_action(cx.listener(|t, _: &FocusToolbar, w, cx| t.focus_toolbar(w, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|t, e: &MouseDownEvent, w, cx| {
                    // Keep GPUI from focusing the editor again after the
                    // menu took focus.
                    w.prevent_default();
                    cx.stop_propagation();
                    t.context_menu_at(e.position, w, cx);
                }),
            )
            .on_hover(cx.listener(|t, &hovered: &bool, _, cx| {
                if !hovered && t.block_drag.is_none() && t.hover_line.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .cursor(CursorStyle::IBeam)
            .relative()
            .w_full()
            .px(px(space::S3))
            .when(config.rich, |d| d.pl(px(GUTTER)))
            .when(config.multiline, |d| d.py(px(space::S2)))
            .when(!config.multiline, |d| {
                d.h(px(INPUT_HEIGHT)).flex().flex_col().justify_center()
            })
            .when(!self.frameless, |d| {
                d.rounded(px(if config.rich { radius::LG } else { radius::MD }))
                    .border_1()
                    .border_color(if invalid {
                        c.danger
                    } else if focused {
                        c.focus_ring
                    } else {
                        c.border_control
                    })
                    .bg(c.bg_sunken)
                    .when(focused, |d| d.shadow(focus_shadow))
            })
            .type_style(&typography::BODY)
            .text_color(c.text_primary)
            .child(EditorElement { view: cx.entity() })
            .children(handles)
            .when(disabled, |d| {
                // Greyed out; the cover takes the pointer so nothing inside
                // reacts.
                d.opacity(0.4).child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .cursor(CursorStyle::OperationNotAllowed),
                )
            });
        // Menus and dialogs sit beside the editor box, not inside it, so
        // their keys never reach the editor's bindings.
        let label = self.label.clone();
        div()
            .debug_selector(move || format!("field:{label}"))
            .relative()
            .w_full()
            .child(editor)
            .children(error_line)
            .children(popup)
            .children(toolbar)
            .children(overlay)
    }
}

// ── the element that draws it ───────────────────────────────────────────────

struct EditorElement {
    view: Entity<TextEditor>,
}

struct LayoutState {
    sources: Rc<Vec<Source>>,
    measured: Rc<RefCell<Option<Laid>>>,
    metrics: Metrics,
}

struct PaintState {
    laid: Rc<Laid>,
    caret: Option<Bounds<Pixels>>,
    selection: Vec<Bounds<Pixels>>,
    placeholder: Option<ShapedLine>,
}

impl Element for EditorElement {
    type RequestLayoutState = LayoutState;
    type PrepaintState = PaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutState) {
        let style = window.text_style();
        let rem = window.rem_size();
        let view = self.view.read(cx);
        let metrics = Metrics {
            font_size: style.font_size.to_pixels(rem),
            line_height: style.line_height_in_pixels(rem),
            wrap: view.editor.config().multiline,
        };
        let colors = cx.theme().colors;
        let sources = Rc::new(sources(
            &view.editor,
            view.editor.preedit(),
            &style.font(),
            &colors,
            view.secret,
        ));
        let min_height = metrics.line_height * view.min_lines;
        let max_fraction = view.max_height;
        let measured = Rc::new(RefCell::new(None));
        let mut layout = Style::default();
        layout.size.width = relative(1.0).into();
        let (src, out) = (sources.clone(), measured.clone());
        let id = window.request_measured_layout(layout, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                _ => px(480.0),
            });
            // A field can always shrink: asked for its smallest width, it
            // answers 0, so it never pushes a row past its container (it
            // still measures its height at a readable width).
            let reported = match (known.width, available.width) {
                (None, AvailableSpace::MinContent) => px(0.0),
                _ => width,
            };
            let laid = shape(&src, width, metrics, window);
            let mut height = laid.height.max(min_height);
            if let Some(fraction) = max_fraction {
                let max = (window.viewport_size().height * fraction).max(min_height);
                height = height.min(max);
            }
            *out.borrow_mut() = Some(laid);
            size(reported, height)
        });
        (
            id,
            LayoutState {
                sources,
                measured,
                metrics,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut LayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> PaintState {
        let mut laid = match state.measured.borrow_mut().take() {
            Some(laid) if laid.width == bounds.size.width => laid,
            _ => shape(&state.sources, bounds.size.width, state.metrics, window),
        };
        let view = self.view.read(cx);
        let editor = &view.editor;
        let sel = editor.selection();
        let caret_point = match editor.preedit() {
            Some(p) => laid.line_of(p.at).map(|line| {
                let disp = line.map.to_display(p.at) + p.selected.end;
                laid.point_for_display(line, disp)
            }),
            None => laid.point_for(sel.head),
        };
        let lh = laid.line_height;
        let caret = caret_point
            .filter(|_| sel.is_empty() || editor.preedit().is_some())
            .map(|p| Bounds::new(p, size(px(CARET_WIDTH), lh)));
        // A single-line field scrolls sideways to keep the caret in view.
        let mut scroll_x = view.scroll_x;
        if !state.metrics.wrap {
            let width = bounds.size.width;
            let text_width = laid
                .lines
                .first()
                .map_or(px(0.0), |l| l.wrapped.unwrapped_layout.width);
            if let Some(p) = caret_point {
                if p.x - scroll_x > width - px(CARET_WIDTH) {
                    scroll_x = p.x - width + px(CARET_WIDTH);
                }
                if p.x < scroll_x {
                    scroll_x = p.x;
                }
            }
            scroll_x = scroll_x
                .min((text_width + px(CARET_WIDTH) - width).max(px(0.0)))
                .max(px(0.0));
        } else {
            scroll_x = px(0.0);
        }
        // A field at its maximum height scrolls up and down; typing or
        // moving the caret brings the caret back into view.
        let visible = bounds.size.height;
        let mut scroll_y = view.scroll_y;
        if view.follow_caret
            && let Some(p) = caret_point
        {
            if p.y < scroll_y {
                scroll_y = p.y;
            }
            if p.y + lh > scroll_y + visible {
                scroll_y = p.y + lh - visible;
            }
        }
        scroll_y = scroll_y
            .min((laid.height - visible).max(px(0.0)))
            .max(px(0.0));
        let selection = if editor.preedit().is_some() {
            Vec::new()
        } else {
            laid.selection_rects(sel.range())
        };
        let placeholder = (editor.is_empty()
            && editor.preedit().is_none()
            && !view.placeholder.is_empty())
        .then(|| {
            let style = window.text_style();
            let run = TextRun {
                len: view.placeholder.len(),
                font: style.font(),
                color: cx.theme().colors.text_muted,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(
                view.placeholder.clone(),
                state.metrics.font_size,
                &[run],
                None,
            )
        });
        laid.origin = bounds.origin;
        laid.scroll_x = scroll_x;
        laid.scroll_y = scroll_y;
        laid.visible_height = visible;
        PaintState {
            laid: Rc::new(laid),
            caret,
            selection,
            placeholder,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut LayoutState,
        state: &mut PaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.view.read(cx).focus.clone();
        let focused = focus.is_focused(window);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        let c = cx.theme().colors;
        let laid = state.laid.clone();
        let lh = laid.line_height;
        let origin = bounds.origin - point(laid.scroll_x, laid.scroll_y);
        let at = |b: &Bounds<Pixels>| Bounds::new(b.origin + origin, b.size);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for line in &laid.lines {
                let top = origin.y + line.top;
                let height = line.height(lh);
                match &line.block {
                    Block::Code { .. } => window.paint_quad(fill(
                        Bounds::new(point(bounds.left(), top), size(bounds.size.width, height)),
                        c.bg_hover,
                    )),
                    Block::Quote => window.paint_quad(fill(
                        Bounds::new(point(origin.x + px(2.0), top), size(px(3.0), height)),
                        c.border_strong,
                    )),
                    _ => {}
                }
            }
            let highlight = if focused { c.bg_selected } else { c.bg_hover };
            for rect in &state.selection {
                window.paint_quad(fill(at(rect), highlight));
            }
            for line in &laid.lines {
                let o = point(origin.x + line.left, origin.y + line.top);
                if let Some(marker) = &line.marker {
                    let x = o.x - marker.width() - px(MARKER_GAP);
                    let _ = marker.paint(point(x, o.y), lh, TextAlign::Left, None, window, cx);
                }
                let _ = line
                    .wrapped
                    .paint_background(o, lh, TextAlign::Left, None, window, cx);
                let _ = line.wrapped.paint(o, lh, TextAlign::Left, None, window, cx);
            }
            if let Some(placeholder) = &state.placeholder {
                let left = laid.lines.first().map_or(px(0.0), |l| l.left);
                let _ = placeholder.paint(
                    point(origin.x + left, origin.y),
                    lh,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if focused && let Some(caret) = &state.caret {
                window.paint_quad(fill(at(caret), c.text_primary));
            }
        });
        // Touch and hold opens the context menu (touch screens).
        let view = self.view.clone();
        window.on_mouse_event(move |e: &LongPressEvent, phase, window, cx| {
            if phase.bubble()
                && e.phase == TouchPhase::Started
                && bounds.contains(&e.start_position)
                && !window.default_prevented()
            {
                window.prevent_default();
                cx.stop_propagation();
                let at = e.position;
                view.update(cx, |t, cx| t.context_menu_at(at, window, cx));
            }
        });
        let (scroll_x, scroll_y) = (laid.scroll_x, laid.scroll_y);
        self.view.update(cx, |view, _| {
            view.layout = Some(laid);
            view.scroll_x = scroll_x;
            view.scroll_y = scroll_y;
            view.follow_caret = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ClipboardItem, TestAppContext, VisualTestContext};
    use kizuna_rich_text::Mention;

    fn open(
        cx: &mut TestAppContext,
        make: fn(&mut Context<TextEditor>) -> TextEditor,
    ) -> (Entity<TextEditor>, &mut VisualTestContext) {
        cx.update(crate::init);
        let (view, cx) = cx.add_window_view(|_, cx| make(cx));
        cx.update(|window, cx| window.focus(&view.read(cx).focus.clone(), cx));
        cx.run_until_parked();
        (view, cx)
    }

    fn rich(cx: &mut Context<TextEditor>) -> TextEditor {
        TextEditor::rich("Message", cx)
    }

    fn debug(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> String {
        cx.update(|_, cx| view.read(cx).editor().debug_text())
    }

    #[test]
    fn display_map_turns_chips_and_composition_into_whole_steps() {
        // "a" + mention (3 bytes, shown as "@Mei") + "b"
        let map = DisplayMap {
            pieces: vec![
                Piece {
                    doc: 0..1,
                    disp: 0..1,
                    atomic: false,
                },
                Piece {
                    doc: 1..4,
                    disp: 1..5,
                    atomic: true,
                },
                Piece {
                    doc: 4..5,
                    disp: 5..6,
                    atomic: false,
                },
            ],
            doc_end: 5,
            disp_len: 6,
        };
        assert_eq!(map.to_display(1), 1);
        assert_eq!(map.to_display(4), 5);
        assert_eq!(map.to_display(5), 6);
        assert_eq!(map.to_doc(2), 1, "left half of a chip snaps to its start");
        assert_eq!(map.to_doc(4), 4, "right half snaps to its end");
        assert_eq!(map.to_doc(6), 5);
        // Composition "にほ" (6 bytes) at offset 1 of "ab".
        let composing = DisplayMap {
            pieces: vec![
                Piece {
                    doc: 0..1,
                    disp: 0..1,
                    atomic: false,
                },
                Piece {
                    doc: 1..1,
                    disp: 1..7,
                    atomic: true,
                },
                Piece {
                    doc: 1..2,
                    disp: 7..8,
                    atomic: false,
                },
            ],
            doc_end: 2,
            disp_len: 8,
        };
        assert_eq!(composing.to_display(1), 1);
        assert_eq!(composing.to_display(2), 8);
        assert_eq!(composing.to_doc(4), 1);
    }

    #[test]
    fn list_numbers_count_per_level_and_restart_after_other_blocks() {
        let mut n = [0; MAX_INDENT as usize + 1];
        let ordered = |indent| Block::List {
            kind: ListKind::Ordered,
            indent,
        };
        let got: Vec<_> = [
            ordered(0),
            ordered(0),
            ordered(1),
            ordered(1),
            ordered(0),
            Block::Paragraph,
            ordered(0),
            Block::bullet(),
        ]
        .iter()
        .map(|b| marker(b, &mut n))
        .collect();
        let want = ["1.", "2.", "1.", "2.", "3.", "", "1.", "•"];
        assert_eq!(
            got.iter()
                .map(|m| m.as_deref().unwrap_or(""))
                .collect::<Vec<_>>(),
            want
        );
    }

    #[test]
    fn utf16_offsets_count_surrogate_pairs() {
        let s = "a🙂é";
        assert_eq!(utf8_to_utf16(s, 5), 3);
        assert_eq!(utf16_to_utf8(s, 3), 5);
        assert_eq!(utf16_to_utf8(s, 99), s.len());
    }

    #[gpui::test]
    fn typing_turns_markdown_into_formatting(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("Ship **it** today");
        assert_eq!(debug(&view, cx), "Ship **it** today\n");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("- milk");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("eggs");
        cx.simulate_keystrokes("tab");
        assert_eq!(debug(&view, cx), "Ship **it** today\n- milk\n  - eggs\n");
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(debug(&view, cx), "Ship **it** today\n- milk\n- eggs\n");
    }

    #[gpui::test]
    fn shortcuts_format_the_selection(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("hello world");
        cx.simulate_keystrokes("alt-shift-left");
        if !MAC {
            cx.simulate_keystrokes("ctrl-shift-left");
        }
        cx.simulate_keystrokes("secondary-b secondary-i");
        assert_eq!(debug(&view, cx), "hello _**world**_\n");
        cx.simulate_keystrokes("secondary-shift-8");
        assert_eq!(debug(&view, cx), "- hello _**world**_\n");
    }

    #[gpui::test]
    fn copy_and_paste_keep_formatting_and_plain_paste_drops_it(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("**bold** and `code`");
        cx.simulate_keystrokes("secondary-a secondary-c");
        let copied = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
        assert_eq!(copied.text().as_deref(), Some("bold and code"));
        cx.simulate_keystrokes("right enter secondary-v");
        assert_eq!(
            debug(&view, cx),
            "**bold** and `code`\n**bold** and `code`\n"
        );
        cx.simulate_keystrokes("enter secondary-shift-v");
        assert_eq!(
            debug(&view, cx),
            "**bold** and `code`\n**bold** and `code`\nbold and code\n"
        );
    }

    #[gpui::test]
    fn secret_fields_hide_their_text_and_never_copy_it(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, |cx| TextEditor::secret("Token", cx));
        cx.simulate_input("4071");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).editor().plain_text()),
            "4071"
        );
        cx.simulate_keystrokes("left backspace");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).editor().plain_text()),
            "401",
            "the caret steps over one hidden digit at a time"
        );
        let (runs, _) = cx.update(|_, cx| view.read(cx).a11y_runs());
        assert_eq!(runs, ["•••"], "screen readers never get the digits");
        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("before".into())));
        cx.simulate_keystrokes("secondary-a secondary-c secondary-x");
        let clip = cx
            .update(|_, cx| cx.read_from_clipboard())
            .expect("clipboard");
        assert_eq!(clip.text().as_deref(), Some("before"), "not copied");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).editor().plain_text()),
            "401",
            "not cut"
        );
    }

    #[gpui::test]
    fn markdown_text_from_other_apps_pastes_formatted(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.update(|_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("- one\n- **two**".into()));
        });
        cx.simulate_keystrokes("secondary-v");
        assert_eq!(debug(&view, cx), "- one\n- **two**\n");
    }

    #[gpui::test]
    fn enter_submits_single_line_fields(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, |cx| TextEditor::single_line("Search", cx));
        let submitted = Rc::new(RefCell::new(0));
        let count = submitted.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &TextEditorEvent, _| {
                if *e == TextEditorEvent::Submit {
                    *count.borrow_mut() += 1;
                }
            })
            .detach();
        });
        cx.simulate_input("find me");
        cx.simulate_keystrokes("enter");
        assert_eq!(*submitted.borrow(), 1);
        assert_eq!(debug(&view, cx), "find me\n");
        // Pasted lines join into one.
        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\nb".into())));
        cx.simulate_keystrokes("secondary-v");
        assert_eq!(debug(&view, cx), "find mea b\n");
    }

    #[gpui::test]
    fn tab_nests_list_items_and_is_never_typed(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        // Outside a list Tab is not consumed (it moves focus; see the
        // Gallery's tab-order test) and types nothing.
        cx.simulate_input("plain");
        cx.simulate_keystrokes("tab");
        assert_eq!(debug(&view, cx), "plain\n");
        cx.update(|window, cx| window.focus(&view.read(cx).focus.clone(), cx));
        cx.simulate_keystrokes("enter");
        cx.simulate_input("- a");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("b");
        cx.simulate_keystrokes("tab");
        assert_eq!(debug(&view, cx), "plain\n- a\n  - b\n");
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(debug(&view, cx), "plain\n- a\n- b\n");
    }

    #[gpui::test]
    fn input_methods_compose_outside_the_document(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("a🙂");
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
                assert_eq!(v.editor().plain_text(), "a🙂");
                assert_eq!(v.marked_text_range(window, cx), Some(3..4));
                assert_eq!(v.text_length_utf16(window, cx), Some(4));
                v.replace_and_mark_text_in_range(None, "にほ", Some(2..2), window, cx);
                v.replace_text_in_range(None, "日本", window, cx);
                assert_eq!(v.editor().plain_text(), "a🙂日本");
                assert_eq!(v.marked_text_range(window, cx), None);
                let sel = v.selected_text_range(false, window, cx).expect("selection");
                assert_eq!(sel.range, 5..5);
            });
        });
    }

    struct People;

    impl MentionSource for People {
        fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
            [
                ("u1", "Mei Chen", "@mei"),
                ("u2", "Mateo Silva", "@mateo"),
                ("u3", "Aiko Tanaka", "@aiko"),
            ]
            .into_iter()
            .filter(|(_, name, _)| name.to_lowercase().contains(&query.to_lowercase()))
            .map(|(id, name, handle)| MentionOption {
                mention: Mention::user(id, name),
                detail: Some(handle.into()),
            })
            .collect()
        }
    }

    fn options(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> Vec<String> {
        view.read_with(cx, |v, _| v.popup_options())
    }

    /// Enter and Space click on key-up (menus, buttons): send both halves.
    fn activate(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).expect("key"),
        });
        cx.run_until_parked();
    }

    fn editor_focused(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| view.read(cx).focus.is_focused(window))
    }

    #[gpui::test]
    fn slash_menu_filters_as_you_type_and_turns_the_block(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("hello");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("/");
        assert!(view.read_with(cx, |v, _| v.popup_open()));
        assert_eq!(
            options(&view, cx).first().map(String::as_str),
            Some(">Text")
        );
        cx.simulate_input("quo");
        assert_eq!(options(&view, cx), [">Quote"]);
        assert!(editor_focused(&view, cx), "focus never leaves the editor");
        cx.simulate_keystrokes("enter");
        assert_eq!(debug(&view, cx), "hello\n> \n", "the /quo text is gone");
        assert!(!view.read_with(cx, |v, _| v.popup_open()));
        cx.simulate_input("cited");
        assert_eq!(debug(&view, cx), "hello\n> cited\n");
        // No match: Enter is a new line again.
        cx.simulate_keystrokes("enter enter");
        cx.simulate_input("/zzz");
        assert!(options(&view, cx).is_empty());
        cx.simulate_keystrokes("enter");
        assert_eq!(debug(&view, cx), "hello\n> cited\n/zzz\n\n");
    }

    #[gpui::test]
    fn slash_menu_keys_move_pick_and_close(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("/");
        cx.simulate_keystrokes("down down");
        assert_eq!(options(&view, cx)[2], ">Numbered list");
        cx.simulate_keystrokes("up up up");
        assert!(
            options(&view, cx)
                .last()
                .is_some_and(|o| o.starts_with('>')),
            "wraps"
        );
        cx.simulate_keystrokes("escape");
        assert!(!view.read_with(cx, |v, _| v.popup_open()));
        cx.simulate_input("x");
        assert!(
            !view.read_with(cx, |v, _| v.popup_open()),
            "stays closed for this /"
        );
        cx.simulate_keystrokes("backspace backspace");
        cx.simulate_input("/b");
        assert_eq!(
            options(&view, cx).first().map(String::as_str),
            Some(">Bulleted list")
        );
        cx.simulate_keystrokes("tab");
        assert_eq!(debug(&view, cx), "- \n", "Tab picks too");
        // A space ends the command.
        cx.simulate_input("/bold now");
        assert!(!view.read_with(cx, |v, _| v.popup_open()));
    }

    #[gpui::test]
    fn mention_picker_inserts_a_chip(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, |cx| TextEditor::rich("Message", cx).mentions(People));
        cx.simulate_input("hi @ma");
        assert_eq!(options(&view, cx), [">Mateo Silva"]);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.plain_text()),
            "hi @Mateo Silva "
        );
        // From the / menu: "Mention someone" types @ and opens the picker.
        cx.simulate_input("/ment");
        cx.simulate_keystrokes("enter");
        assert_eq!(options(&view, cx).len(), 3);
        cx.simulate_keystrokes("down enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.plain_text()),
            "hi @Mateo Silva @Mateo Silva "
        );
    }

    #[gpui::test]
    fn context_menu_opens_by_keyboard_and_gives_focus_back(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("hello");
        cx.simulate_keystrokes("shift-f10");
        let labels = view.read_with(cx, |v, cx| {
            v.open_menu()
                .map(|m| {
                    m.read(cx)
                        .items()
                        .iter()
                        .map(|i| format!("{}{}", i.label, if i.disabled { " (off)" } else { "" }))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        assert_eq!(
            labels,
            [
                "Cut (off)",
                "Copy (off)",
                "Paste",
                "Paste as plain text",
                "Select all",
                "Format",
                "Turn into",
                "Block"
            ]
        );
        assert!(!editor_focused(&view, cx), "the menu has focus");
        cx.simulate_keystrokes("escape");
        assert!(!view.read_with(cx, |v, _| v.overlay_open()));
        assert!(editor_focused(&view, cx));
        // Turn into ▸ Quote, by keyboard only.
        cx.simulate_keystrokes("shift-f10 end up right down down down");
        assert_eq!(
            view.read_with(cx, |v, cx| v
                .open_menu()
                .and_then(|m| m.read(cx).open_submenu())),
            Some(6)
        );
        activate(cx, "enter");
        assert_eq!(debug(&view, cx), "> hello\n");
        assert!(editor_focused(&view, cx));
        // ← closes the submenu, back on its item.
        cx.simulate_keystrokes("shift-f10 end up right left");
        assert_eq!(
            view.read_with(cx, |v, cx| v
                .open_menu()
                .and_then(|m| m.read(cx).open_submenu())),
            None
        );
        cx.simulate_keystrokes("escape");
        assert!(editor_focused(&view, cx));
    }

    /// The composer inside a scrolling page, like the Gallery.
    struct Page {
        editor: Entity<TextEditor>,
        scroll: gpui::ScrollHandle,
        /// Scroll events that reached the page, whatever the hit test says.
        seen: Rc<std::cell::Cell<usize>>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child({
                    let seen = self.seen.clone();
                    gpui::canvas(
                        |_, _, _| {},
                        move |_, (), window, _| {
                            let seen = seen.clone();
                            window.on_mouse_event(move |_: &gpui::ScrollEvent, phase, _, _| {
                                if phase == gpui::DispatchPhase::Bubble {
                                    seen.set(seen.get() + 1);
                                }
                            });
                        },
                    )
                    .size_0()
                })
                .child(div().h(px(150.0)))
                .child(self.editor.clone())
                .child(div().h(px(3000.0)))
        }
    }

    #[gpui::test]
    fn an_open_menu_stays_put_and_blocks_the_page_behind_it(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (page, cx) = cx.add_window_view(|_, cx| Page {
            editor: cx.new(rich),
            scroll: gpui::ScrollHandle::new(),
            seen: Rc::default(),
        });
        cx.simulate_resize(size(px(800.0), px(600.0)));
        let view = page.read_with(cx, |p, _| p.editor.clone());
        cx.update(|window, cx| window.focus(&view.read(cx).focus.clone(), cx));
        cx.run_until_parked();
        cx.simulate_input("hello world");
        let text_at = view
            .read_with(cx, |v, _| v.caret_bounds(2))
            .expect("laid out")
            .center();
        // Without a menu the page scrolls (so the counter below means something).
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(400.0), px(500.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-10.0))),
            ..Default::default()
        });
        assert_eq!(page.read_with(cx, |p, _| p.seen.get()), 1);
        page.update(cx, |p, _| {
            p.seen.set(0);
            p.scroll.set_offset(point(px(0.0), px(0.0)));
        });
        cx.run_until_parked();
        cx.simulate_mouse_down(text_at, MouseButton::Right, gpui::Modifiers::none());
        cx.simulate_mouse_up(text_at, MouseButton::Right, gpui::Modifiers::none());
        assert!(view.read_with(cx, |v, _| v.overlay_open()));
        assert!(
            !editor_focused(&view, cx),
            "the menu keeps focus after a right-click"
        );
        cx.simulate_keystrokes("down down");
        assert_eq!(
            debug(&view, cx),
            "hello world\n",
            "arrows move in the menu, not the text"
        );
        let menu = cx.debug_bounds("context-menu").expect("menu drawn");
        // Scrolling over the menu or the page moves neither.
        for at in [menu.center(), point(px(400.0), px(500.0))] {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-200.0))),
                ..Default::default()
            });
        }
        assert_eq!(
            page.read_with(cx, |p, _| p.seen.get()),
            0,
            "no scroll reached the page"
        );
        let offset = page.read_with(cx, |p, _| p.scroll.offset());
        assert_eq!(offset.y, px(0.0), "the page did not scroll");
        assert_eq!(
            cx.debug_bounds("context-menu"),
            Some(menu),
            "the menu did not move"
        );
        // Moving the mouse over the text behind it does not select or hover.
        cx.simulate_mouse_move(text_at, None, gpui::Modifiers::none());
        assert!(view.read_with(cx, |v, _| v.hover_line.is_none()));
        // A press outside closes the menu without touching the text.
        let before = view.read_with(cx, |v, _| v.editor.selection());
        cx.simulate_mouse_down(
            point(px(700.0), px(560.0)),
            MouseButton::Left,
            gpui::Modifiers::none(),
        );
        cx.simulate_mouse_up(
            point(px(700.0), px(560.0)),
            MouseButton::Left,
            gpui::Modifiers::none(),
        );
        assert!(!view.read_with(cx, |v, _| v.overlay_open()));
        assert_eq!(view.read_with(cx, |v, _| v.editor.selection()), before);
        assert!(editor_focused(&view, cx));
    }

    #[gpui::test]
    fn the_slash_menu_holds_the_pointer_and_the_page_still(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (page, cx) = cx.add_window_view(|_, cx| Page {
            editor: cx.new(rich),
            scroll: gpui::ScrollHandle::new(),
            seen: Rc::default(),
        });
        cx.simulate_resize(size(px(800.0), px(500.0)));
        let view = page.read_with(cx, |p, _| p.editor.clone());
        cx.update(|window, cx| window.focus(&view.read(cx).focus.clone(), cx));
        for _ in 0..8 {
            cx.simulate_input("a line");
            cx.simulate_keystrokes("shift-enter");
        }
        cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.move_to(0, false))));
        cx.run_until_parked();
        let line_two = view
            .read_with(cx, |v, _| v.caret_bounds(14))
            .expect("laid out")
            .center();
        cx.simulate_mouse_move(line_two, None, gpui::Modifiers::none());
        assert!(
            view.read_with(cx, |v, _| v.hover_line.is_some()),
            "hover works"
        );
        cx.simulate_mouse_move(point(px(700.0), px(20.0)), None, gpui::Modifiers::none());
        cx.simulate_input("/");
        assert!(view.read_with(cx, |v, _| v.popup_open()));
        let popup = cx.debug_bounds("listbox-popup").expect("popup drawn");
        assert!(popup.contains(&line_two), "the list covers line two");
        // The text under the list is not hovered through it.
        cx.simulate_mouse_move(line_two, None, gpui::Modifiers::none());
        assert!(
            view.read_with(cx, |v, _| v.hover_line.is_none()),
            "no hover behind"
        );
        // Scrolling over the list, the text or the page moves only the list.
        let p0 = page.read_with(cx, |p, _| p.scroll.offset());
        for at in [popup.center(), point(px(700.0), px(450.0))] {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-60.0))),
                ..Default::default()
            });
        }
        assert_eq!(
            page.read_with(cx, |p, _| p.scroll.offset()),
            p0,
            "page still"
        );
        assert_eq!(
            page.read_with(cx, |p, _| p.seen.get()),
            0,
            "nothing reached it"
        );
        // ↑ ↓ keep the highlighted option in view, past every group heading.
        let count = options(&view, cx).len();
        for step in 0..count + 2 {
            cx.simulate_keystrokes(if step == 0 { "up" } else { "down" });
            cx.run_until_parked();
            let popup = cx.debug_bounds("listbox-popup").expect("popup drawn");
            let row = cx.debug_bounds("listbox-active").expect("active row");
            assert!(
                row.top() >= popup.top() - px(0.5) && row.bottom() <= popup.bottom() + px(0.5),
                "step {step}: {row:?} outside {popup:?}"
            );
        }
        assert!(view.read_with(cx, |v, _| v.popup_open()));
    }

    #[gpui::test]
    fn a_long_message_scrolls_inside_the_composer(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (page, cx) = cx.add_window_view(|_, cx| Page {
            editor: cx.new(rich),
            scroll: gpui::ScrollHandle::new(),
            seen: Rc::default(),
        });
        cx.simulate_resize(size(px(800.0), px(600.0)));
        let view = page.read_with(cx, |p, _| p.editor.clone());
        cx.update(|window, cx| window.focus(&view.read(cx).focus.clone(), cx));
        cx.run_until_parked();
        for _ in 0..40 {
            cx.simulate_input("a line of a long message");
            cx.simulate_keystrokes("shift-enter");
        }
        cx.simulate_input("the end");
        cx.run_until_parked();
        let geometry = |cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                let laid = v.layout.as_ref().expect("laid out");
                (laid.origin.y, laid.visible_height, laid.height, v.scroll_y)
            })
        };
        let (top, visible, height, scrolled) = geometry(cx);
        assert!(
            visible <= px(240.0),
            "at most 40 % of the window: {visible:?}"
        );
        assert!(height > visible * 2.0, "the text is taller than the box");
        assert!(scrolled > px(0.0), "scrolled to the caret");
        let end = view.read_with(cx, |v, _| v.editor.text().len() - 1);
        let caret = view
            .read_with(cx, |v, _| v.caret_bounds(end))
            .expect("caret");
        assert!(
            caret.top() >= top && caret.bottom() <= top + visible + px(1.0),
            "the caret is in view: {caret:?} in {top:?}+{visible:?}"
        );
        // The wheel scrolls the composer and never the page.
        let over = point(px(400.0), top + visible / 2.0);
        cx.simulate_event(gpui::ScrollEvent {
            position: over,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(100.0))),
            ..Default::default()
        });
        assert_eq!(geometry(cx).3, scrolled - px(100.0));
        assert_eq!(page.read_with(cx, |p, _| p.seen.get()), 0);
        cx.simulate_event(gpui::ScrollEvent {
            position: over,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(5000.0))),
            ..Default::default()
        });
        assert_eq!(geometry(cx).3, px(0.0));
        cx.simulate_event(gpui::ScrollEvent {
            position: over,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(50.0))),
            ..Default::default()
        });
        assert_eq!(
            page.read_with(cx, |p, _| p.seen.get()),
            0,
            "not even at the top: a swipe never carries on into the page"
        );
        // Typing brings the caret back.
        cx.simulate_input("!");
        cx.run_until_parked();
        assert!(geometry(cx).3 > px(0.0));
    }

    #[gpui::test]
    fn link_dialog_adds_edits_and_removes_links(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("see docs");
        cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.select(4, 8))));
        cx.simulate_keystrokes("secondary-shift-u");
        assert!(view.read_with(cx, |v, _| v.link_dialog().is_some()));
        cx.simulate_input("kizuna.app");
        cx.simulate_keystrokes("enter");
        assert!(view.read_with(cx, |v, _| v.link_dialog().is_none()));
        assert!(editor_focused(&view, cx));
        let link =
            |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.editor.link_at_selection());
        cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.move_to(6, false))));
        assert_eq!(link(cx), Some((4..8, "https://kizuna.app".to_owned())));
        // Editing shows the address; Esc changes nothing.
        cx.simulate_keystrokes("secondary-shift-u");
        let shown = view.read_with(cx, |v, cx| {
            v.link_dialog()
                .map(|d| d.read(cx).field().read(cx).editor().plain_text())
        });
        assert_eq!(shown.as_deref(), Some("https://kizuna.app"));
        cx.simulate_keystrokes("escape");
        assert!(editor_focused(&view, cx));
        assert_eq!(
            link(cx).map(|(_, u)| u),
            Some("https://kizuna.app".to_owned())
        );
        // An empty address removes it; a bad one is refused.
        cx.simulate_keystrokes("secondary-shift-u");
        cx.simulate_input("not a link");
        cx.simulate_keystrokes("enter");
        assert!(
            view.read_with(cx, |v, _| v.link_dialog().is_some()),
            "refused"
        );
        cx.simulate_keystrokes("secondary-a backspace enter");
        assert!(editor_focused(&view, cx));
        cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.move_to(6, false))));
        assert_eq!(link(cx), None);
    }

    #[gpui::test]
    fn blocks_move_and_duplicate_by_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("one");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("- two");
        cx.simulate_keystrokes("alt-shift-up");
        assert_eq!(debug(&view, cx), "- two\none\n");
        cx.simulate_keystrokes("alt-shift-down");
        assert_eq!(debug(&view, cx), "one\n- two\n");
        cx.simulate_keystrokes("secondary-d");
        assert_eq!(debug(&view, cx), "one\n- two\n- two\n");
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(debug(&view, cx), "one\n- two\n");
        // Without a mention source @ is just a character.
        cx.simulate_input(" @me");
        assert!(!view.read_with(cx, |v, _| v.popup_open()));
    }

    #[gpui::test]
    fn selection_toolbar_is_reachable_by_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.simulate_input("make it bold");
        cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.select(8, 12))));
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-f10");
        assert!(!editor_focused(&view, cx), "focus is on the toolbar");
        activate(cx, "enter");
        cx.simulate_keystrokes("right");
        activate(cx, "space");
        assert_eq!(debug(&view, cx), "make it _**bold**_\n");
        cx.simulate_keystrokes("escape");
        assert!(editor_focused(&view, cx));
    }

    #[gpui::test]
    fn mentions_read_as_their_label(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, rich);
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.update_editor(cx, |e| {
                    e.insert_text("hi ");
                    e.insert_mention(&Mention::user("1", "Mei"));
                });
                let (runs, (_, head)) = v.a11y_runs();
                assert_eq!(runs, ["hi @Mei "]);
                assert_eq!(head, (0, 8));
            });
        });
    }
}
