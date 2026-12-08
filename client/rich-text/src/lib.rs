//! Kizuna's rich-text model (slice 1.4, ADR 026): the document behind every
//! text field and the composer, editing commands, and conversion to and from
//! HTML, markdown and plain text. No GPUI: the view lives in the kit (`client/ui-kit`, rebuilt in v2).
//!
//! Built on proven crates rather than a home-grown core: Loro holds the
//! document (rich text with marks, stable cursors, undo, mergeable updates
//! for drafts on several devices), html5ever parses pasted HTML,
//! pulldown-cmark parses markdown, unicode-segmentation finds graphemes and
//! words.

pub mod clipboard;
pub mod doc;
pub mod editor;
pub mod fragment;
pub mod html;
pub mod markdown;
pub mod schema;

pub use clipboard::Clip;
pub use doc::{Document, LineInfo, Span};
pub use editor::{Config, Editor, Preedit, Selection, Trigger, TriggerKind, Unit};
pub use fragment::{Fragment, Inline, Line};
pub use schema::{
    Block, ListKind, MAX_INDENT, Mark, Marks, Mention, MentionKind, OBJECT, safe_url,
};
