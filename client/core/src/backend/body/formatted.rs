//! A formatted body as the person wrote it (F-C31; the composer's, V3.2):
//! the composer's lines, each a paragraph, a list item, a quote line or a
//! code line holding text and mentions, sent as the wire's blocks (Kizuna
//! markdown AST v1, `formatting.proto`) and checked as the server checks
//! them (`kizuna_contract_messaging::formatting::checked`, the one rule).
//!
//! - **Words:** the server writes a formatted body's plain text itself
//!   (each line's text, mentions as their tokens, lines joined by `\n`,
//!   blank lines at either end dropped); [`Formatted::text`] writes the
//!   same, so a send waiting here reads as the server will keep it.
//! - **Plain stays plain:** a body that is only paragraphs without marks
//!   (mentions allowed: they are tokens in the text) is stored by the
//!   server without its blocks; [`words_to_send`] sends it as plain text,
//!   so the mock, the server and your pending row agree.
//! - **Your row:** [`Formatted::body`] builds its render form once, as a
//!   formatted body read off the wire is built (`Builder`).

use kizuna_contract_messaging::{
    self as wire, BlockKind, MentionKind, formatting, inline::Node, mentions,
};

use super::Body;
use super::builder::{Builder, Line};
use super::form::{Marks, Mention, Span};

/// A formatted body as the person wrote it, line by line (the wire's
/// blocks).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Formatted {
    pub lines: Vec<FormattedLine>,
}

/// One line: what kind it is, and its text and mentions in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedLine {
    pub kind: LineKind,
    pub spans: Vec<Span>,
}

/// What a line is (the wire's block kinds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    Paragraph,
    /// A bulleted item, `indent` levels deep (0 to 2).
    Bullet {
        indent: u8,
    },
    /// A numbered item, `indent` levels deep (0 to 2); the wire carries no
    /// number: readers count them.
    Numbered {
        indent: u8,
    },
    Quote,
    /// A line of code (plain text only); consecutive ones are one block.
    /// `lang` may be empty.
    Code {
        lang: String,
    },
}

impl FormattedLine {
    /// A paragraph of `spans`.
    #[must_use]
    pub fn paragraph(spans: Vec<Span>) -> Self {
        Self {
            kind: LineKind::Paragraph,
            spans,
        }
    }

    /// Its plain text as the server writes it: its text, mentions as their
    /// tokens.
    fn plain(&self) -> String {
        let mut out = String::new();
        for span in &self.spans {
            match span {
                Span::Text { text, .. } => out.push_str(text),
                Span::Mention(m) => out.push_str(&token(*m)),
            }
        }
        out
    }

    /// Blank, as the server drops it at either end: not code, and nothing
    /// but white space.
    fn blank(&self) -> bool {
        !matches!(self.kind, LineKind::Code { .. }) && self.plain().trim().is_empty()
    }

    /// Only plain words (mentions allowed) in a paragraph, as sent.
    fn is_plain(&self) -> bool {
        self.kind == LineKind::Paragraph
            && self.spans.iter().all(|s| match s {
                Span::Text { text, marks } => text.is_empty() || as_sent(marks).is_plain(),
                Span::Mention(_) => true,
            })
    }

    /// As the wire's block. Empty text is left out (the wire takes no
    /// empty run); a code line's text goes without marks, as code is plain.
    fn block(&self) -> wire::Block {
        let code = matches!(self.kind, LineKind::Code { .. });
        let (kind, indent, lang) = match &self.kind {
            LineKind::Paragraph => (BlockKind::Paragraph, 0, String::new()),
            LineKind::Bullet { indent } => (BlockKind::Bullet, *indent, String::new()),
            LineKind::Numbered { indent } => (BlockKind::Ordered, *indent, String::new()),
            LineKind::Quote => (BlockKind::Quote, 0, String::new()),
            LineKind::Code { lang } => (BlockKind::Code, 0, lang.clone()),
        };
        let inlines = self
            .spans
            .iter()
            .filter_map(|span| match span {
                Span::Text { text, .. } if text.is_empty() => None,
                Span::Text { text, .. } if code => Some(run(text, &Marks::default())),
                Span::Text { text, marks } => Some(run(text, marks)),
                Span::Mention(m) => Some(mention(*m)),
            })
            .collect();
        wire::Block {
            indent: u32::from(indent),
            lang,
            ..formatting::block(kind, inlines)
        }
    }

    /// What kind of line the builder starts for it.
    fn line(&self) -> Line {
        match &self.kind {
            LineKind::Paragraph => Line::Paragraph,
            LineKind::Bullet { indent } => Line::Bullet { indent: *indent },
            LineKind::Numbered { indent } => Line::Ordered { indent: *indent },
            LineKind::Quote => Line::Quote,
            LineKind::Code { lang } => Line::Code { lang: lang.clone() },
        }
    }
}

/// A run of `text` with `marks`, as the wire's inline.
fn run(text: &str, marks: &Marks) -> wire::Inline {
    formatting::run(text, |r| {
        r.bold = marks.bold;
        r.italic = marks.italic;
        r.strike = marks.strike;
        r.code = marks.code;
        r.spoiler = marks.spoiler;
        r.link = marks.link.clone().unwrap_or_default();
    })
}

/// `marks` as they come back from the wire: an empty link is none.
fn as_sent(marks: &Marks) -> Marks {
    Marks {
        link: marks.link.clone().filter(|l| !l.is_empty()),
        ..marks.clone()
    }
}

/// A mention as the wire's node.
fn mention(m: Mention) -> wire::Inline {
    let (kind, id) = match m {
        Mention::Person(id) => (MentionKind::User, id.to_wire()),
        Mention::Role(id) => (MentionKind::Role, id.to_wire()),
        Mention::Channel(id) => (MentionKind::Channel, id.to_wire()),
        Mention::Here => (MentionKind::Here, Vec::new()),
        Mention::Everyone => (MentionKind::Everyone, Vec::new()),
    };
    wire::Inline {
        node: Some(Node::Mention(wire::MentionNode {
            kind: kind.into(),
            id,
        })),
    }
}

/// A mention's token in the plain text, as the server writes it
/// (`formatting`'s, the `mentions` module's syntax; ids lowercase and
/// hyphenated, as [`super::super::Id`] writes them).
fn token(m: Mention) -> String {
    match m {
        Mention::Person(id) => mentions::user_token(id.as_bytes()),
        Mention::Role(id) => mentions::role_token(id.as_bytes()),
        Mention::Channel(id) => format!("<#{id}>"),
        Mention::Here => "<!here>".to_owned(),
        Mention::Everyone => "<!channel>".to_owned(),
    }
}

impl Formatted {
    /// The lines the server keeps: blank lines at either end dropped.
    fn kept(&self) -> &[FormattedLine] {
        let first = self.lines.iter().position(|l| !l.blank());
        let last = self.lines.iter().rposition(|l| !l.blank());
        match (first, last) {
            (Some(first), Some(last)) => self.lines.get(first..=last).unwrap_or_default(),
            _ => &[],
        }
    }

    /// Checked by the contract's rules (its words); leading and trailing
    /// blank lines dropped.
    ///
    /// # Errors
    /// The rule broken, in the server's words (`EMPTY_BODY`,
    /// `BODY_TOO_LONG`, `formatting::BAD_FORMAT`, `BAD_LINK`,
    /// `TOO_COMPLEX`, or the body rule's for a run's text).
    pub fn check(&self) -> Result<(), &'static str> {
        self.checked(false).map(|_| ())
    }

    /// As the server keeps it: checked, its plain text written, and no
    /// blocks if it is plain (`may_be_empty`: a send with files, whose
    /// words may be left out).
    ///
    /// # Errors
    /// As [`Formatted::check`].
    pub fn checked(&self, may_be_empty: bool) -> Result<wire::Body, &'static str> {
        formatting::checked(Some(&self.wire()), may_be_empty)
    }

    /// The plain text the server writes from it (lines joined by `\n`,
    /// mentions as tokens, blank lines at either end dropped).
    #[must_use]
    pub fn text(&self) -> String {
        self.kept()
            .iter()
            .map(FormattedLine::plain)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Only paragraphs of unmarked words (mentions allowed, as tokens in
    /// the text): the server keeps it as plain text, so it is sent as
    /// plain text instead.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.kept().iter().all(FormattedLine::is_plain)
    }

    /// The same lines, blank ones at either end dropped.
    #[must_use]
    pub fn trimmed(&self) -> Self {
        Self {
            lines: self.kept().to_vec(),
        }
    }

    /// Its blocks on the wire (`Body.rich`).
    #[must_use]
    pub fn rich(&self) -> wire::RichText {
        wire::RichText {
            blocks: self.kept().iter().map(FormattedLine::block).collect(),
        }
    }

    /// Its wire body: [`Formatted::text`] and [`Formatted::rich`].
    #[must_use]
    pub fn wire(&self) -> wire::Body {
        wire::Body {
            text: self.text(),
            rich: Some(self.rich()),
        }
    }

    /// Its render form, built once (what your row shows while it is on its
    /// way, and once the server answered).
    #[must_use]
    pub fn body(&self) -> Body {
        let text = self.text();
        if self.is_plain() {
            return Body::plain(text);
        }
        // As the protocol reads the blocks back (`wire::messaging::rich`):
        // no empty text, a code line's text plain, an empty link none.
        let mut builder = Builder::new();
        for line in self.kept() {
            let code = matches!(line.kind, LineKind::Code { .. });
            builder.line(line.line());
            for span in &line.spans {
                match span {
                    Span::Text { text, .. } if text.is_empty() => {}
                    Span::Text { text, .. } if code => builder.text(text, &Marks::default()),
                    Span::Text { text, marks } => builder.text(text, &as_sent(marks)),
                    Span::Mention(m) => builder.mention(*m),
                }
            }
            if builder.is_cut() {
                break;
            }
        }
        builder.body(text)
    }
}

/// The words a send or an edit carries, checked as the server checks them:
/// `formatted` (if any) by the contract's formatting rules, else `text` by
/// the body rule; `may_be_empty`: a send with files, whose words may be
/// left out. The text to send, and the formatted body to send with it:
/// `None` when there is none, and when `formatted` turned out plain (the
/// server would keep it as plain text; mentions stay as their tokens).
///
/// # Errors
/// The rule broken, in the server's words.
pub fn words_to_send(
    text: &str,
    formatted: Option<Formatted>,
    may_be_empty: bool,
) -> Result<(String, Option<Formatted>), &'static str> {
    let Some(formatted) = formatted else {
        return super::super::body_with_files(text, may_be_empty).map(|text| (text, None));
    };
    let checked = formatted.checked(may_be_empty)?;
    let rich = checked.rich.is_some().then(|| formatted.trimmed());
    Ok((checked.text, rich))
}
