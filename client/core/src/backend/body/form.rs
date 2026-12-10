//! The render form's types: plain data the kit draws one to one, `Send`
//! and `Sync`, with no GPUI or theme values (roles only: a [`Marker`] says
//! a bullet, the kit picks its glyph per level).

use crate::backend::{ChannelId, PersonId, RoleId};

/// A body as the kit draws it: its blocks in order, made only by
/// [`super::Builder`] (and so always within [`super::FORM_MAX`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BodyForm {
    pub(super) blocks: Vec<Block>,
    pub(super) emoji: Vec<String>,
    pub(super) cut: bool,
}

impl BodyForm {
    /// The blocks, in order.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// When the body is only emoji and white space: its emoji (1 to
    /// [`super::JUMBO_MAX`] clusters, each as written), for the kit to draw
    /// jumbo if it knows every one (docs/04 §8.8.2); otherwise empty and
    /// the body is drawn as text. Any word, mention, link or formatting
    /// leaves it empty.
    #[must_use]
    pub fn only_emoji(&self) -> &[String] {
        &self.emoji
    }

    /// The body was longer than [`super::FORM_MAX`] (only a misbehaving
    /// server sends one): the rest was left out, and the kit may end it
    /// with "…".
    #[must_use]
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// No blocks (a message of files only).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Every mention, in reading order: what a row turns into words.
    pub fn mentions(&self) -> impl Iterator<Item = &Mention> {
        self.blocks
            .iter()
            .flat_map(Block::lines)
            .flatten()
            .filter_map(|span| match span {
                Span::Mention(m) => Some(m),
                Span::Text { .. } => None,
            })
    }
}

/// One block of a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// A line of text (an empty one: a blank line).
    Paragraph(Vec<Span>),
    /// A list item `indent` levels deep (0 to 2), after its marker (in a
    /// gutter per level, docs/04 §9.3).
    Item {
        marker: Marker,
        indent: u8,
        spans: Vec<Span>,
    },
    /// Quote lines that follow each other, one bar beside them all.
    Quote(Vec<Vec<Span>>),
    /// Code lines that follow each other, as one block: plain text, lines
    /// joined by `\n` (tabs, spaces and empty lines kept), and the
    /// language for highlighting (may be empty).
    Code { lang: String, text: String },
}

impl Block {
    /// The block's lines of spans (one for a paragraph or an item; a
    /// quote's each; none for code, whose text is plain).
    #[must_use]
    pub fn lines(&self) -> &[Vec<Span>] {
        match self {
            Self::Paragraph(spans) | Self::Item { spans, .. } => std::slice::from_ref(spans),
            Self::Quote(lines) => lines,
            Self::Code { .. } => &[],
        }
    }
}

/// What starts a list item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    /// A bullet; the kit's glyph for its level (• ◦ ▪).
    Bullet,
    /// Its number: items count per level from 1, and start again after
    /// anything that isn't a deeper item.
    Number(u32),
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    /// Text with its formatting: never empty, no line breaks.
    Text { text: String, marks: Marks },
    /// A mention (a pill, docs/04 §9.3).
    Mention(Mention),
}

/// A run's formatting.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// Inline code.
    pub code: bool,
    /// Hidden until clicked; its author always reads it.
    pub spoiler: bool,
    /// Where it links: http, https or mailto only.
    pub link: Option<String>,
}

impl Marks {
    /// No formatting at all.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Who or what a mention names, by id; the row shows their name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mention {
    Person(PersonId),
    Role(RoleId),
    /// A channel link (`#design`): it pings nobody.
    Channel(ChannelId),
    /// @here: the channel's people who are online.
    Here,
    /// @channel (or @everyone): everyone who can see the channel.
    Everyone,
}
