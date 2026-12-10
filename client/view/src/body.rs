//! A message's words as a row draws them (C31): the **render form**,
//! plain data the kit draws one to one (docs/04 §9.3 "Rich text", §9.6
//! message rows).
//!
//! The form is built once per message version, where the message is read:
//! the protocol reads the wire's body as it decodes the frame, which on
//! the desktop is the socket thread, so the engine, the stores and this
//! crate only ever hold bodies already parsed. Every copy of the message
//! shares its form ([`Body::shared_form`], an `Arc`); a row's model holds
//! that pointer and never parses, per frame or per build. An edit is a
//! new version, read again where it arrives.
//!
//! The types live in `kizuna-client-core` (`backend::body`): the form
//! travels inside the message from the protocol through the hand-over and
//! the stores, and core is the one crate below all of them. They are
//! re-exported here, where view models name them, and follow this crate's
//! rules: plain `Send` data, and roles, not theme values (a [`Marker`]
//! says a bullet or a number; the kit picks the glyph per level and the
//! gutter).
//!
//! What the kit makes of each part:
//!
//! - [`Block::Paragraph`]: a line of spans; an empty one is a blank line.
//! - [`Block::Item`]: a list item in its level's gutter after its
//!   [`Marker`].
//! - [`Block::Quote`]: its lines beside one bar.
//! - [`Block::Code`]: one code block, its text plain (highlighted by its
//!   language when the kit knows it).
//! - [`Span::Text`]: text with its [`Marks`]; a link opens only through
//!   the host's link handling (http, https and mailto only reach the
//!   form).
//! - [`Span::Mention`]: a pill; the row's model turns the [`Mention`]'s id
//!   into its words (S3).
//! - [`BodyForm::only_emoji`]: the body is only emoji, drawn jumbo when
//!   the kit knows every one (§8.8.2).
//! - [`BodyForm::is_cut`]: the body was past [`FORM_MAX`] (only a
//!   misbehaving server sends one); the row may end it with "…".

pub use kizuna_client_core::backend::body::{
    Block, Body, BodyForm, FORM_MAX, JUMBO_MAX, Marker, Marks, Mention, Span,
};
