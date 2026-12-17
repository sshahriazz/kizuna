//! A message's words as kept (O5): the server's plain text and its render
//! form, block by block, so a formatted message shows as it did. Read
//! back through the core's [`Builder`], the one way to make a form: it
//! bounds and checks what it is given as it does for the wire.

use kizuna_client_core::backend::Body;
use kizuna_client_core::backend::body::{Block, Builder, Line, Marker, Marks, Mention, Span};
use serde::{Deserialize, Serialize};

use super::record::{id, parse};

#[derive(Serialize, Deserialize)]
pub(super) struct BodyValue {
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<BlockValue>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
enum BlockValue {
    Paragraph {
        s: Vec<SpanValue>,
    },
    /// A list item: numbered or a bullet, `indent` levels deep.
    Item {
        numbered: bool,
        indent: u8,
        s: Vec<SpanValue>,
    },
    Quote {
        lines: Vec<Vec<SpanValue>>,
    },
    Code {
        lang: String,
        text: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SpanValue {
    /// Text with its marks (bits: bold 1, italic 2, strike 4, code 8,
    /// spoiler 16) and its link.
    T {
        t: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        m: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
    Person(String),
    Role(String),
    Channel(String),
    Here,
    Everyone,
}

/// serde's `skip_serializing_if` takes a reference.
fn is_zero(m: &u8) -> bool {
    *m == 0
}

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const STRIKE: u8 = 4;
const CODE: u8 = 8;
const SPOILER: u8 = 16;

/// `body` as kept.
pub(super) fn encode(body: &Body) -> BodyValue {
    let blocks = body
        .form()
        .blocks()
        .iter()
        .map(|block| match block {
            Block::Paragraph(spans) => BlockValue::Paragraph { s: spans_of(spans) },
            Block::Item {
                marker,
                indent,
                spans,
            } => BlockValue::Item {
                numbered: matches!(marker, Marker::Number(_)),
                indent: *indent,
                s: spans_of(spans),
            },
            Block::Quote(lines) => BlockValue::Quote {
                lines: lines.iter().map(|l| spans_of(l)).collect(),
            },
            Block::Code { lang, text } => BlockValue::Code {
                lang: lang.clone(),
                text: text.clone(),
            },
        })
        .collect();
    BodyValue {
        text: body.text().to_owned(),
        blocks,
    }
}

fn spans_of(spans: &[Span]) -> Vec<SpanValue> {
    spans
        .iter()
        .map(|span| match span {
            Span::Text { text, marks } => SpanValue::T {
                t: text.clone(),
                m: bits(marks),
                link: marks.link.clone(),
            },
            Span::Mention(Mention::Person(p)) => SpanValue::Person(id(*p)),
            Span::Mention(Mention::Role(r)) => SpanValue::Role(id(*r)),
            Span::Mention(Mention::Channel(c)) => SpanValue::Channel(id(*c)),
            Span::Mention(Mention::Here) => SpanValue::Here,
            Span::Mention(Mention::Everyone) => SpanValue::Everyone,
        })
        .collect()
}

fn bits(marks: &Marks) -> u8 {
    [
        (marks.bold, BOLD),
        (marks.italic, ITALIC),
        (marks.strike, STRIKE),
        (marks.code, CODE),
        (marks.spoiler, SPOILER),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(0, |all, (_, bit)| all | bit)
}

/// The body kept in `value`, its form built again.
///
/// # Errors
/// A mention's id isn't one.
pub(super) fn decode(value: BodyValue) -> Result<Body, String> {
    let mut b = Builder::new();
    for block in value.blocks {
        match block {
            BlockValue::Paragraph { s } => {
                b.line(Line::Paragraph);
                write(&mut b, s)?;
            }
            BlockValue::Item {
                numbered,
                indent,
                s,
            } => {
                b.line(if numbered {
                    Line::Ordered { indent }
                } else {
                    Line::Bullet { indent }
                });
                write(&mut b, s)?;
            }
            BlockValue::Quote { lines } => {
                for line in lines {
                    b.line(Line::Quote);
                    write(&mut b, line)?;
                }
            }
            BlockValue::Code { lang, text } => {
                for line in text.split('\n') {
                    b.line(Line::Code { lang: lang.clone() });
                    b.text(line, &Marks::default());
                }
            }
        }
    }
    Ok(b.body(value.text))
}

fn write(b: &mut Builder, spans: Vec<SpanValue>) -> Result<(), String> {
    for span in spans {
        match span {
            SpanValue::T { t, m, link } => {
                let marks = Marks {
                    bold: m & BOLD != 0,
                    italic: m & ITALIC != 0,
                    strike: m & STRIKE != 0,
                    code: m & CODE != 0,
                    spoiler: m & SPOILER != 0,
                    link,
                };
                b.text(&t, &marks);
            }
            SpanValue::Person(p) => b.mention(Mention::Person(parse(&p, "a mention")?)),
            SpanValue::Role(r) => b.mention(Mention::Role(parse(&r, "a mention")?)),
            SpanValue::Channel(c) => b.mention(Mention::Channel(parse(&c, "a mention")?)),
            SpanValue::Here => b.mention(Mention::Here),
            SpanValue::Everyone => b.mention(Mention::Everyone),
        }
    }
    Ok(())
}
