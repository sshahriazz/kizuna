//! Building a form, line by line (the wire's shape, and the editor's: a
//! body is lines, each a paragraph, a list item, a quote line or a code
//! line, holding text and mentions). The builder groups and counts:
//! consecutive quote lines become one quote, consecutive code lines one
//! code block, ordered items are numbered per level. It spends a budget
//! of [`FORM_MAX`] as it goes and keeps nothing past it.

use std::sync::Arc;

use kizuna_contract_messaging::formatting::LANG_MAX;
use kizuna_contract_messaging::hidden_format;

use super::form::{Block, BodyForm, Marker, Marks, Mention, Span};
use super::{Body, FORM_MAX, emoji, links};

/// The deepest list level (three levels, 0 to 2: the wire's
/// `formatting::INDENT_MAX`); deeper is drawn at it.
const DEEPEST: u8 = 2;
/// List levels, each counted on its own.
const LEVELS: usize = DEEPEST as usize + 1;

/// What a line is (the wire's block kinds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Paragraph,
    /// A bulleted item, `indent` levels deep (0 to 2).
    Bullet {
        indent: u8,
    },
    /// A numbered item, `indent` levels deep (0 to 2).
    Ordered {
        indent: u8,
    },
    Quote,
    /// A line of code; consecutive ones are one block. `lang` may be empty.
    Code {
        lang: String,
    },
}

impl Line {
    /// Within what the form draws: three list levels, a language of at
    /// most `LANG_MAX` characters.
    fn bounded(self) -> Self {
        match self {
            Self::Bullet { indent } => Self::Bullet {
                indent: indent.min(DEEPEST),
            },
            Self::Ordered { indent } => Self::Ordered {
                indent: indent.min(DEEPEST),
            },
            Self::Code { lang } if lang.chars().count() > LANG_MAX => Self::Code {
                lang: lang.chars().take(LANG_MAX).collect(),
            },
            other => other,
        }
    }
}

/// Builds a [`BodyForm`] (and so a [`Body`]): start each line with
/// [`Builder::line`], then write its text and mentions in order. Text
/// before the first line starts a paragraph.
#[derive(Debug)]
pub struct Builder {
    blocks: Vec<Block>,
    /// The line being written, and its spans.
    open: Option<(Line, Vec<Span>)>,
    /// What is left of [`FORM_MAX`].
    left: usize,
    cut: bool,
    /// Ordered items counted per level since their list began.
    numbers: [u32; LEVELS],
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    /// Nothing written yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            blocks: Vec::new(),
            open: None,
            left: FORM_MAX,
            cut: false,
            numbers: [0; LEVELS],
        }
    }

    /// Starts a line of `kind` (the one before it ends). Each line after
    /// the first spends one (its line break).
    pub fn line(&mut self, kind: Line) {
        if self.cut {
            return;
        }
        let first = self.open.is_none() && self.blocks.is_empty();
        if !first && !self.spend(1) {
            return;
        }
        self.close();
        self.open = Some((kind.bounded(), Vec::new()));
    }

    /// `text` on the current line, with `marks`. Control characters (but
    /// tabs), line breaks and hidden characters are left out. Links
    /// written in it become links unless it already is one, is code or a
    /// spoiler. A code line takes plain text only.
    pub fn text(&mut self, text: &str, marks: &Marks) {
        if self.cut {
            return;
        }
        let code_line = self.in_code();
        let kept = self.take(text);
        if kept.is_empty() {
            return;
        }
        if code_line {
            self.push(kept, Marks::default());
            return;
        }
        // A cut text may end inside a link: none is made from it.
        let find_links = marks.link.is_none() && !marks.code && !marks.spoiler && !self.cut;
        if !find_links {
            self.push(kept, marks.clone());
            return;
        }
        for (piece, link) in links::split(&kept) {
            let marks = match link {
                Some(url) => Marks {
                    link: Some(url.to_owned()),
                    ..marks.clone()
                },
                None => marks.clone(),
            };
            self.push(piece.to_owned(), marks);
        }
    }

    /// `mention` on the current line; it spends one. Code holds none.
    pub fn mention(&mut self, mention: Mention) {
        if self.cut || self.in_code() || !self.spend(1) {
            return;
        }
        self.spans().push(Span::Mention(mention));
    }

    /// Whether the bound was reached: whatever comes now is left out.
    #[must_use]
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// The body: `text` as the server wrote it, with this form.
    #[must_use]
    pub fn body(self, text: impl Into<String>) -> Body {
        Body {
            text: text.into(),
            form: Arc::new(self.finish()),
        }
    }

    /// The form, its last line ended.
    pub(super) fn finish(mut self) -> BodyForm {
        self.close();
        let emoji = emoji::only(&self.blocks);
        BodyForm {
            blocks: self.blocks,
            emoji,
            cut: self.cut,
        }
    }

    fn in_code(&self) -> bool {
        matches!(self.open, Some((Line::Code { .. }, _)))
    }

    /// Spends `n`; false (and cut) if not that much is left.
    fn spend(&mut self, n: usize) -> bool {
        match self.left.checked_sub(n) {
            Some(left) => {
                self.left = left;
                true
            }
            None => {
                self.left = 0;
                self.cut = true;
                false
            }
        }
    }

    /// `text`'s characters that are drawn, as many as are left; cut if
    /// not all fit.
    fn take(&mut self, text: &str) -> String {
        let mut kept = String::with_capacity(text.len().min(self.left.saturating_mul(4)));
        for c in text.chars().filter(|&c| drawn(c)) {
            if !self.spend(1) {
                break;
            }
            kept.push(c);
        }
        kept
    }

    /// The current line's spans (a paragraph is started if none is).
    fn spans(&mut self) -> &mut Vec<Span> {
        let (_, spans) = self
            .open
            .get_or_insert_with(|| (Line::Paragraph, Vec::new()));
        spans
    }

    /// Text on the current line, joined to the text before it when their
    /// marks are the same.
    fn push(&mut self, text: String, marks: Marks) {
        if text.is_empty() {
            return;
        }
        let spans = self.spans();
        if let Some(Span::Text {
            text: last,
            marks: before,
        }) = spans.last_mut()
            && *before == marks
        {
            last.push_str(&text);
            return;
        }
        spans.push(Span::Text { text, marks });
    }

    /// Ends the current line: a block of its own, or the last block's
    /// next line (a quote's, a code block's).
    fn close(&mut self) {
        let Some((kind, spans)) = self.open.take() else {
            return;
        };
        let block = match kind {
            Line::Paragraph => {
                self.numbers = [0; LEVELS];
                Block::Paragraph(spans)
            }
            Line::Quote => {
                self.numbers = [0; LEVELS];
                if let Some(Block::Quote(lines)) = self.blocks.last_mut() {
                    lines.push(spans);
                    return;
                }
                Block::Quote(vec![spans])
            }
            Line::Code { lang } => {
                self.numbers = [0; LEVELS];
                let line = plain_text(&spans);
                if let Some(Block::Code { lang: first, text }) = self.blocks.last_mut() {
                    text.push('\n');
                    text.push_str(&line);
                    if first.is_empty() {
                        *first = lang;
                    }
                    return;
                }
                Block::Code { lang, text: line }
            }
            Line::Bullet { indent } => {
                self.count(indent, false);
                Block::Item {
                    marker: Marker::Bullet,
                    indent,
                    spans,
                }
            }
            Line::Ordered { indent } => Block::Item {
                marker: Marker::Number(self.count(indent, true)),
                indent,
                spans,
            },
        };
        self.blocks.push(block);
    }

    /// An item at `indent`: deeper levels start again; a numbered one
    /// counts on at its level (its number), a bullet starts it again.
    fn count(&mut self, indent: u8, numbered: bool) -> u32 {
        let level = usize::from(indent);
        for deeper in self.numbers.iter_mut().skip(level + 1) {
            *deeper = 0;
        }
        let Some(n) = self.numbers.get_mut(level) else {
            return 0;
        };
        *n = if numbered { n.saturating_add(1) } else { 0 };
        *n
    }
}

/// Whether `c` is drawn in a span: not a line break, another control
/// character (tabs are kept) or a hidden one (the server refuses them).
fn drawn(c: char) -> bool {
    (c == '\t' || !c.is_control()) && !hidden_format(c)
}

/// A code line's text (its spans are plain text only).
fn plain_text(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        if let Span::Text { text, .. } = span {
            out.push_str(text);
        }
    }
    out
}
