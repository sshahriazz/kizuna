//! A send's formatted body (F-C31) as kept: its lines as JSON, each its
//! kind and its spans (text with its marks, or a mention by its id's UUID
//! text). Read back, a line or a span the engine does not know is
//! damaged; the body is then checked as a new send's is, by the record.

use std::ops::Not;

use kizuna_client_core::backend::body::{Marks, Mention, Span};
use kizuna_client_core::backend::{
    ChannelId, Formatted, FormattedLine, LineKind, PersonId, RoleId,
};
use serde::{Deserialize, Serialize};

/// One line as kept.
#[derive(Serialize, Deserialize)]
pub(super) struct Line {
    kind: Kind,
    /// A list item's depth (0 for other lines).
    #[serde(default, skip_serializing_if = "is_zero")]
    indent: u8,
    /// A code line's language (empty for other lines).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    lang: String,
    spans: Vec<Piece>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Paragraph,
    Bullet,
    Numbered,
    Quote,
    Code,
}

/// One span as kept.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Piece {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "Not::not")]
        italic: bool,
        #[serde(default, skip_serializing_if = "Not::not")]
        strike: bool,
        #[serde(default, skip_serializing_if = "Not::not")]
        code: bool,
        #[serde(default, skip_serializing_if = "Not::not")]
        spoiler: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
    Person {
        id: String,
    },
    Role {
        id: String,
    },
    Channel {
        id: String,
    },
    Here,
    Everyone,
}

/// serde's `skip_serializing_if` takes a reference.
fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// `formatted`'s lines as kept.
pub(super) fn encode(formatted: &Formatted) -> Vec<Line> {
    formatted.lines.iter().map(line).collect()
}

fn line(l: &FormattedLine) -> Line {
    let (kind, indent, lang) = match &l.kind {
        LineKind::Paragraph => (Kind::Paragraph, 0, String::new()),
        LineKind::Bullet { indent } => (Kind::Bullet, *indent, String::new()),
        LineKind::Numbered { indent } => (Kind::Numbered, *indent, String::new()),
        LineKind::Quote => (Kind::Quote, 0, String::new()),
        LineKind::Code { lang } => (Kind::Code, 0, lang.clone()),
    };
    Line {
        kind,
        indent,
        lang,
        spans: l.spans.iter().map(piece).collect(),
    }
}

fn piece(span: &Span) -> Piece {
    match span {
        Span::Text { text, marks } => Piece::Text {
            text: text.clone(),
            bold: marks.bold,
            italic: marks.italic,
            strike: marks.strike,
            code: marks.code,
            spoiler: marks.spoiler,
            link: marks.link.clone(),
        },
        Span::Mention(Mention::Person(id)) => Piece::Person { id: id.to_string() },
        Span::Mention(Mention::Role(id)) => Piece::Role { id: id.to_string() },
        Span::Mention(Mention::Channel(id)) => Piece::Channel { id: id.to_string() },
        Span::Mention(Mention::Here) => Piece::Here,
        Span::Mention(Mention::Everyone) => Piece::Everyone,
    }
}

/// The formatted body in `lines` (not yet checked by the formatting
/// rules: the record checks it as a new send's).
///
/// # Errors
/// What is wrong with it, in words for the log (never its contents).
pub(super) fn decode(lines: Vec<Line>) -> Result<Formatted, &'static str> {
    let lines = lines
        .into_iter()
        .map(|l| {
            let kind = match l.kind {
                Kind::Bullet => LineKind::Bullet { indent: l.indent },
                Kind::Numbered => LineKind::Numbered { indent: l.indent },
                _ if l.indent != 0 => return Err("an indented line that is not a list's"),
                Kind::Code => LineKind::Code { lang: l.lang },
                _ if !l.lang.is_empty() => return Err("a language on a line not of code"),
                Kind::Paragraph => LineKind::Paragraph,
                Kind::Quote => LineKind::Quote,
            };
            let spans = l.spans.into_iter().map(span).collect::<Result<_, _>>()?;
            Ok(FormattedLine { kind, spans })
        })
        .collect::<Result<_, _>>()?;
    Ok(Formatted { lines })
}

fn span(piece: Piece) -> Result<Span, &'static str> {
    let mention = match piece {
        Piece::Text {
            text,
            bold,
            italic,
            strike,
            code,
            spoiler,
            link,
        } => {
            let marks = Marks {
                bold,
                italic,
                strike,
                code,
                spoiler,
                link,
            };
            return Ok(Span::Text { text, marks });
        }
        Piece::Person { id } => {
            Mention::Person(PersonId::parse(&id).map_err(|_| "a mention's id")?)
        }
        Piece::Role { id } => Mention::Role(RoleId::parse(&id).map_err(|_| "a mention's id")?),
        Piece::Channel { id } => {
            Mention::Channel(ChannelId::parse(&id).map_err(|_| "a mention's id")?)
        }
        Piece::Here => Mention::Here,
        Piece::Everyone => Mention::Everyone,
    };
    Ok(Span::Mention(mention))
}
