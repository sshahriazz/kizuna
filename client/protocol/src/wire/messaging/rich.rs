//! A message's body as the app keeps it (C31): the wire's plain `text`
//! and, when it was formatted, its `rich` blocks (Kizuna markdown AST v1,
//! `formatting.proto`) read into the render form. Read where the frame is
//! decoded, which on the desktop is the socket thread: once per message
//! version, never on the app's thread.
//!
//! The server is the spec: formatted blocks are read only when the
//! contract's own check (`formatting::checked`, the server's on every send
//! and edit) takes them. Blocks it would refuse (an unknown block or
//! mention kind, a list deeper than three levels, a link that isn't http,
//! https or mailto, too many blocks or inlines, text past the bound, …)
//! are shown as the body's plain text, which the server wrote too.
//! Bytes that aren't UTF-8 never get here: the server's strings are Rust
//! `String`s, and prost refuses a frame holding them whole.

use kizuna_client_core::backend::Id;
use kizuna_client_core::backend::body::{Body, Builder, Line, Marks, Mention};
use kizuna_contract_messaging::inline::Node;
use kizuna_contract_messaging::{self as messaging, BlockKind, MentionKind, formatting};

/// `wire` as the app keeps it: its formatted blocks when the server could
/// have written them, otherwise its plain text.
pub(super) fn body(wire: &messaging::Body) -> Body {
    let formatted = wire.rich.as_ref().is_some_and(|r| !r.blocks.is_empty());
    if !formatted {
        return Body::plain(wire.text.as_str());
    }
    // The check drops blank lines at either end, and says "plain" (no
    // `rich`) for paragraphs without formatting: the text reads the same.
    let built = formatting::checked(Some(wire), true)
        .ok()
        .and_then(|checked| checked.rich)
        .and_then(|rich| read(&rich));
    match built {
        Some(builder) => builder.body(wire.text.as_str()),
        None => Body::plain(wire.text.as_str()),
    }
}

/// The form of checked blocks; `None` if a node can't be read (a
/// mention's id that names nothing).
fn read(rich: &messaging::RichText) -> Option<Builder> {
    let mut builder = Builder::new();
    for block in &rich.blocks {
        builder.line(line(block)?);
        for inline in &block.inlines {
            match inline.node.as_ref()? {
                Node::Run(run) => builder.text(&run.text, &marks(run)),
                Node::Mention(m) => builder.mention(mention(m)?),
            }
        }
        if builder.is_cut() {
            break;
        }
    }
    Some(builder)
}

/// What kind of line `block` is.
fn line(block: &messaging::Block) -> Option<Line> {
    let indent = u8::try_from(block.indent).ok()?;
    Some(match block.kind() {
        BlockKind::Paragraph => Line::Paragraph,
        BlockKind::Bullet => Line::Bullet { indent },
        BlockKind::Ordered => Line::Ordered { indent },
        BlockKind::Quote => Line::Quote,
        BlockKind::Code => Line::Code {
            lang: block.lang.clone(),
        },
        BlockKind::Unspecified => return None,
    })
}

/// A run's formatting.
fn marks(run: &messaging::Run) -> Marks {
    Marks {
        bold: run.bold,
        italic: run.italic,
        strike: run.strike,
        code: run.code,
        spoiler: run.spoiler,
        link: (!run.link.is_empty()).then(|| run.link.clone()),
    }
}

/// Whom a mention names.
fn mention(m: &messaging::MentionNode) -> Option<Mention> {
    Some(match m.kind() {
        MentionKind::User => Mention::Person(Id::from_wire(&m.id).ok()?),
        MentionKind::Role => Mention::Role(Id::from_wire(&m.id).ok()?),
        MentionKind::Channel => Mention::Channel(Id::from_wire(&m.id).ok()?),
        MentionKind::Here => Mention::Here,
        MentionKind::Everyone => Mention::Everyone,
        MentionKind::Unspecified => return None,
    })
}
