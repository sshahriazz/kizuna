//! What a person wrote, as the app keeps and draws it (C31): a message's
//! plain text and its **render form** ([`BodyForm`]), the blocks and spans
//! the kit draws (docs/04 §9.3 "Rich text", §9.6 message rows).
//!
//! # Built once, where the message is read
//!
//! A [`Body`] holds its form from the moment it exists: the only ways to
//! make one ([`Body::plain`], [`Builder::body`]) build it. The protocol
//! reads the wire's `Body` (its `text`, and `rich`, the formatted body in
//! Kizuna markdown AST v1) where it decodes the frame, which on the
//! desktop is the socket thread, so the engine and the stores only ever
//! receive bodies already parsed. They keep them as they came: the form is
//! shared ([`Arc`]) by every copy of the message (its window, the pins,
//! saved and search lists, a reply's quote) and by the view models drawn
//! from it. An edit is a new version of the message, read again the same
//! way. Nothing parses a body per frame or per view-model build.
//!
//! The parse is portable (here and in `kizuna-client-protocol`'s
//! `wire::messaging`); only the thread is the host's (ADR 038). The one
//! body built on the engine's thread is the person's own, sent or edited
//! from this device and shown before the server's copy: the words they
//! typed, at most `BODY_MAX` characters, once, when the server answers.
//! The mock (a test fixture) builds each of its messages' bodies once, as
//! it writes the message.
//!
//! # What the form says
//!
//! - [`Block`]s: paragraphs; list items with their [`Marker`] (a bullet, or
//!   their number, counted per level) and level; quotes (consecutive quote
//!   lines together); code blocks (consecutive code lines together, with
//!   their language), whose text is plain.
//! - [`Span`]s: text with its [`Marks`] (bold, italic, strike, inline code,
//!   spoiler, a link: http, https or mailto only), and [`Mention`]s by id
//!   (a person, a role, a channel, @here, @channel). The row turns each
//!   mention into its words (S3).
//! - Links written in text (`https://…`) are links, found as the server
//!   finds them for link cards (not in code or a spoiler).
//! - A body of only emoji lists them ([`BodyForm::only_emoji`]) for the
//!   kit to draw jumbo (§8.8.2); emoji inside text stay text, drawn by the
//!   OS font (§8.8).
//!
//! # Bounded, never wrong, never stuck
//!
//! A form holds at most [`FORM_MAX`]: characters of text, line breaks and
//! mentions together. Every body the server can store fits; what a
//! misbehaving server sends past it is cut ([`BodyForm::is_cut`]), and no
//! link is made from a cut word. A plain body is read in one pass that
//! stops at the bound; control and hidden characters (`hidden_format`)
//! are left out of the form. A
//! formatted body the server could not have written is shown as its plain
//! text (the protocol checks it with the contract's own
//! `formatting::checked`). Nothing here panics (the portable lints) and
//! every step is linear in what it reads.

mod builder;
mod emoji;
mod form;
mod formatted;
mod links;
mod plain;

#[cfg(test)]
mod tests;

use std::sync::Arc;

pub use builder::{Builder, Line};
pub use form::{Block, BodyForm, Marker, Marks, Mention, Span};
pub use formatted::{Formatted, FormattedLine, LineKind, words_to_send};

/// The most a [`BodyForm`] holds: characters of text, line breaks and
/// mentions, counted together. The server's own bound on a body's text
/// (`BODY_MAX`, whose count includes each line break and each mention's
/// token), so every body it stores fits whole.
pub const FORM_MAX: usize = kizuna_contract_messaging::BODY_MAX;

/// The most emoji a body of only emoji shows jumbo (docs/04 §8.8.2: 1 to
/// 10, counted as grapheme clusters); more stay text.
pub const JUMBO_MAX: usize = 10;

/// A message's words (its `body` field in the catalog): the server's plain
/// text, and the render form built from it or from its formatted body.
///
/// Cloning shares the form: it is built once per message version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// As the server wrote it (mentions as their tokens, lines joined by
    /// `\n`): what search, copy, notifications and excerpts read.
    text: String,
    form: Arc<BodyForm>,
}

impl Body {
    /// A plain-text body: one paragraph per line, the mention tokens the
    /// server writes (`<@id>`, `<@&id>`, `<#id>`, `<!here>`, `<!channel>`)
    /// as mentions, and links written in it as links.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        let form = plain::form(&text);
        Self {
            text,
            form: Arc::new(form),
        }
    }

    /// The words as the server wrote them.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What the kit draws.
    #[must_use]
    pub fn form(&self) -> &BodyForm {
        &self.form
    }

    /// The form itself, shared, for a view model to hold: a pointer copy,
    /// never a parse or a deep copy.
    #[must_use]
    pub fn shared_form(&self) -> Arc<BodyForm> {
        Arc::clone(&self.form)
    }
}

/// A plain-text body ([`Body::plain`]).
impl From<&str> for Body {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

/// A plain-text body ([`Body::plain`]).
impl From<String> for Body {
    fn from(text: String) -> Self {
        Self::plain(text)
    }
}
