//! Formatted bodies (slice 6.4; docs/01 §6.5): the rules a body's Kizuna
//! markdown AST v1 (`formatting.proto`) must follow, checked by the server
//! on every send and edit, and the plain text it writes from them.
//!
//! [`checked`] is the one entry point: a plain-text body goes through
//! [`crate::body`] as before; a formatted one is checked node by node,
//! its leading and trailing blank lines dropped, and its `text` written
//! from the blocks (each block's runs, mentions as their tokens, lines
//! joined by `\n`). A formatted body that turns out to be plain paragraphs
//! is stored as plain text.

use crate::{
    BODY_MAX, BODY_TOO_LONG, Block, BlockKind, Body, EMPTY_BODY, Inline, MentionKind, MentionNode,
    RichText, Run, body, hidden_format, inline::Node, mentions,
};

/// The most blocks (lines) in one body. A code block (6.6: consecutive
/// code lines) is bounded by this and [`BODY_MAX`]; its lines come back
/// byte for byte (tabs, spaces and empty lines kept).
pub const BLOCKS_MAX: usize = 500;
/// The most inlines (runs and mentions) in one body.
pub const INLINES_MAX: usize = 2_000;
/// The deepest list item: three levels, 0 to 2.
pub const INDENT_MAX: u32 = 2;
/// The longest link, in characters.
pub const LINK_MAX: usize = 2_048;
/// The longest code language name, in characters.
pub const LANG_MAX: usize = 32;

/// A node or a combination the format doesn't allow (an app sent what
/// it shouldn't have).
pub const BAD_FORMAT: &str = "This message's formatting isn't supported.";
/// A link that isn't http, https or mailto, or is too long.
pub const BAD_LINK: &str = "Links must start with http://, https:// or mailto:.";
/// Too many lines or pieces.
pub const TOO_COMPLEX: &str = "This message has too much formatting.";

/// `asked` as stored: checked, with its plain text written by the server.
/// `may_be_empty`: a message with files may have no words (then the answer
/// is an empty body).
///
/// # Errors
/// [`EMPTY_BODY`], [`BODY_TOO_LONG`], [`BAD_FORMAT`], [`BAD_LINK`],
/// [`TOO_COMPLEX`], or the body rules' refusals for a run's text.
pub fn checked(asked: Option<&Body>, may_be_empty: bool) -> Result<Body, &'static str> {
    let rich = asked
        .and_then(|b| b.rich.as_ref())
        .filter(|r| !r.blocks.is_empty());
    let Some(rich) = rich else {
        let raw = asked.map_or("", |b| b.text.as_str());
        if may_be_empty && raw.trim().is_empty() {
            return Ok(Body::default());
        }
        return Ok(Body {
            text: body(raw)?,
            rich: None,
        });
    };
    if rich.blocks.len() > BLOCKS_MAX
        || rich.blocks.iter().map(|b| b.inlines.len()).sum::<usize>() > INLINES_MAX
    {
        return Err(TOO_COMPLEX);
    }
    for b in &rich.blocks {
        block_ok(b)?;
    }
    let blank = |b: &Block| b.kind() != BlockKind::Code && line(b).trim().is_empty();
    let first = rich.blocks.iter().position(|b| !blank(b));
    let last = rich.blocks.iter().rposition(|b| !blank(b));
    let (Some(first), Some(last)) = (first, last) else {
        return if may_be_empty {
            Ok(Body::default())
        } else {
            Err(EMPTY_BODY)
        };
    };
    let blocks = &rich.blocks[first..=last];
    let text = blocks.iter().map(line).collect::<Vec<_>>().join("\n");
    if text.chars().count() > BODY_MAX {
        return Err(BODY_TOO_LONG);
    }
    let plain = blocks.iter().all(|b| {
        b.kind() == BlockKind::Paragraph
            && b.inlines.iter().all(|i| match &i.node {
                Some(Node::Run(r)) => !marked(r),
                _ => true,
            })
    });
    if plain {
        return Ok(Body {
            text: body(&text)?,
            rich: None,
        });
    }
    Ok(Body {
        text,
        rich: Some(RichText {
            blocks: blocks.to_vec(),
        }),
    })
}

/// Whether `r` carries any formatting.
fn marked(r: &Run) -> bool {
    r.bold || r.italic || r.strike || r.code || r.spoiler || !r.link.is_empty()
}

fn block_ok(b: &Block) -> Result<(), &'static str> {
    let kind = BlockKind::try_from(b.kind).map_err(|_| BAD_FORMAT)?;
    let list = matches!(kind, BlockKind::Bullet | BlockKind::Ordered);
    let code = kind == BlockKind::Code;
    if kind == BlockKind::Unspecified
        || b.indent > INDENT_MAX
        || (b.indent > 0 && !list)
        || (!b.lang.is_empty() && !code)
        || !lang_ok(&b.lang)
    {
        return Err(BAD_FORMAT);
    }
    for i in &b.inlines {
        match &i.node {
            Some(Node::Run(r)) => {
                run_ok(r)?;
                if code && marked(r) {
                    return Err(BAD_FORMAT);
                }
            }
            Some(Node::Mention(m)) => {
                if code {
                    return Err(BAD_FORMAT);
                }
                mention_ok(m)?;
            }
            None => return Err(BAD_FORMAT),
        }
    }
    Ok(())
}

fn lang_ok(lang: &str) -> bool {
    lang.chars().count() <= LANG_MAX
        && lang
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+#-._".contains(c))
}

fn run_ok(r: &Run) -> Result<(), &'static str> {
    if r.text.is_empty() {
        return Err(BAD_FORMAT);
    }
    if r.text.chars().any(|c| c.is_control() && c != '\t') {
        return Err("Remove the control characters from the message.");
    }
    if r.text.chars().any(hidden_format) {
        return Err("Remove the hidden characters from the message.");
    }
    if !r.link.is_empty() && !link_ok(&r.link) {
        return Err(BAD_LINK);
    }
    Ok(())
}

/// http(s) or mailto, with something after the scheme, no spaces, control
/// or hidden characters, at most [`LINK_MAX`].
fn link_ok(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let scheme = ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len());
    scheme
        && url.chars().count() <= LINK_MAX
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || hidden_format(c))
}

fn mention_ok(m: &MentionNode) -> Result<(), &'static str> {
    let kind = MentionKind::try_from(m.kind).map_err(|_| BAD_FORMAT)?;
    let needs_id = matches!(
        kind,
        MentionKind::User | MentionKind::Role | MentionKind::Channel
    );
    let ok = match kind {
        MentionKind::Unspecified => false,
        _ if needs_id => m.id.len() == 16,
        _ => m.id.is_empty(),
    };
    if ok { Ok(()) } else { Err(BAD_FORMAT) }
}

/// A block's plain text: its runs, mentions as their tokens.
fn line(b: &Block) -> String {
    let mut out = String::new();
    for i in &b.inlines {
        match &i.node {
            Some(Node::Run(r)) => out.push_str(&r.text),
            Some(Node::Mention(m)) => out.push_str(&token(m)),
            None => {}
        }
    }
    out
}

/// A mention's token in the plain text (the `mentions` module's syntax;
/// `<#id>` for a channel link).
fn token(m: &MentionNode) -> String {
    let id: Option<[u8; 16]> = m.id.as_slice().try_into().ok();
    match (m.kind(), id) {
        (MentionKind::User, Some(id)) => mentions::user_token(&id),
        (MentionKind::Role, Some(id)) => mentions::role_token(&id),
        (MentionKind::Channel, Some(id)) => format!("<#{}>", mentions::hyphenated(&id)),
        (MentionKind::Here, _) => "<!here>".into(),
        (MentionKind::Everyone, _) => "<!channel>".into(),
        _ => String::new(),
    }
}

/// One inline of plain text with `f` applied (for building bodies).
#[must_use]
pub fn run(text: &str, f: impl FnOnce(&mut Run)) -> Inline {
    let mut r = Run {
        text: text.into(),
        ..Run::default()
    };
    f(&mut r);
    Inline {
        node: Some(Node::Run(r)),
    }
}

/// A block of `kind` holding `inlines`.
#[must_use]
pub fn block(kind: BlockKind, inlines: Vec<Inline>) -> Block {
    Block {
        kind: kind.into(),
        inlines,
        ..Block::default()
    }
}

#[cfg(test)]
#[path = "formatting_tests.rs"]
mod tests;
