//! The rows put together once: each model row's words as `SharedString`s, its body's lines
//! (runs and links), its people and its element id, kept by the row's key and made again only
//! when the row changed (a message row unchanged since the last build is the same `Arc`, so the
//! check is a pointer's). Drawing a row then copies pointers; nothing is formatted or joined
//! each frame.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui::SharedString;
use kizuna_client_view::channel::reactors;
use kizuna_client_view::channel::{
    AddReaction, ChannelRow, Content, Face, MessageRow, RowKey, SystemPart, SystemRow,
};
use kizuna_session::{ChannelId, MessageId};
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::emoji::catalog;
use kizuna_ui_kit::message::{BodyBlock, SystemPiece, SystemText};

use super::body;

/// The rows put together, by key.
#[derive(Default)]
pub struct RowCache {
    rows: HashMap<RowKey, (ChannelRow, Rc<Prepared>)>,
}

impl RowCache {
    /// `row`, put together: the kept one while the row is unchanged.
    pub fn get(&mut self, row: &ChannelRow) -> Rc<Prepared> {
        let key = row.key();
        if let Some((source, prepared)) = self.rows.get(&key)
            && source == row
        {
            return Rc::clone(prepared);
        }
        let prepared = Rc::new(Prepared::new(row));
        self.rows.insert(key, (row.clone(), Rc::clone(&prepared)));
        prepared
    }

    /// Forgets the rows not among `keep` (the model's window).
    pub fn keep<'a>(&mut self, keep: impl IntoIterator<Item = &'a ChannelRow>) {
        let keep: HashSet<RowKey> = keep.into_iter().map(ChannelRow::key).collect();
        self.rows.retain(|key, _| keep.contains(key));
    }
}

/// A row, put together.
pub enum Prepared {
    Top {
        text: SharedString,
        failed: bool,
        label: SharedString,
    },
    Divider {
        text: SharedString,
        strong: bool,
        label: SharedString,
    },
    Message(Box<PreparedMessage>),
    System(PreparedSystem),
}

impl Prepared {
    fn new(row: &ChannelRow) -> Self {
        match row {
            ChannelRow::Top(top) => Self::Top {
                text: shared(&top.text),
                failed: top.retry,
                label: shared(&top.a11y_label),
            },
            ChannelRow::Day(day) => Self::Divider {
                text: shared(&day.label),
                strong: false,
                label: shared(&day.a11y_label),
            },
            ChannelRow::NewMessages(new) => Self::Divider {
                text: shared(&new.label),
                strong: true,
                label: shared(&new.a11y_label),
            },
            ChannelRow::Message(message) => Self::Message(Box::new(PreparedMessage::new(message))),
            ChannelRow::System(system) => Self::System(PreparedSystem::new(system)),
        }
    }
}

/// A message row, put together.
pub struct PreparedMessage {
    pub row: Arc<MessageRow>,
    /// The row's element id ("m-…", "l-…"): its parts' state is kept under it.
    pub id: SharedString,
    pub label: SharedString,
    pub author: Person,
    pub name: SharedString,
    pub time: SharedString,
    pub gutter: SharedString,
    pub full_time: SharedString,
    pub edited: Option<(SharedString, SharedString)>,
    pub reply: Option<PreparedReply>,
    pub body: Option<PreparedBody>,
    pub cards: Vec<PreparedCard>,
    pub reactions: Option<PreparedReactions>,
    pub thread: Option<PreparedThread>,
    pub note: Option<SharedString>,
}

/// A body's blocks and, for a body of only emoji, the emoji.
pub type PreparedBody = (Arc<[BodyBlock]>, Arc<[SharedString]>);

/// A reply's quote.
pub struct PreparedReply {
    pub to: MessageId,
    pub author: SharedString,
    pub text: SharedString,
    pub gone: bool,
    pub label: SharedString,
}

/// A link's card.
pub struct PreparedCard {
    pub url: SharedString,
    pub site: SharedString,
    pub title: Option<SharedString>,
    pub description: Option<SharedString>,
}

/// The reactions bar.
#[derive(Default)]
pub struct PreparedReactions {
    pub label: SharedString,
    pub chips: Vec<PreparedChip>,
    pub add: PreparedAdd,
}

/// One emoji's chip.
#[derive(Clone)]
pub struct PreparedChip {
    pub emoji: SharedString,
    /// Its CLDR name, or the characters for an emoji the build doesn't know (§8.8.5).
    pub name: SharedString,
    /// Until who reacted is known at this count: "12 people reacted with :party-popper:" (the
    /// tooltip) and "… with party popper" (the description).
    pub counted: (SharedString, SharedString),
    pub count: u32,
    pub mine: bool,
    pub toggles: bool,
}

/// The add chip.
#[derive(Default)]
pub enum PreparedAdd {
    Offered,
    Full(SharedString),
    #[default]
    None,
}

/// The thread summary.
pub struct PreparedThread {
    /// The thread's own channel (pressing the summary opens it).
    pub channel: ChannelId,
    pub faces: Vec<Person>,
    pub count: SharedString,
    pub last: SharedString,
    pub label: SharedString,
}

impl PreparedMessage {
    fn new(row: &Arc<MessageRow>) -> Self {
        let body = match &row.content {
            Content::Form(form) => {
                Some((body::blocks(form, &row.mentions), body::only_emoji(form)))
            }
            Content::Deleted | Content::Unreadable => None,
        };
        Self {
            row: Arc::clone(row),
            id: row_id(row.key),
            label: shared(&row.a11y_label),
            author: person(&row.author),
            name: shared(&row.author.name),
            time: shared(&row.time.label),
            gutter: shared(&row.time.gutter),
            full_time: shared(&row.time.full),
            edited: row
                .edited
                .as_ref()
                .map(|e| (shared(&e.label), shared(&e.full))),
            reply: row.reply.as_ref().map(|reply| PreparedReply {
                to: reply.to,
                author: reply.author.as_deref().map(shared).unwrap_or_default(),
                text: shared(&reply.text),
                gone: reply.gone || reply.author.is_none(),
                label: shared(&reply.a11y_label),
            }),
            body,
            cards: row
                .link_cards
                .iter()
                .map(|card| PreparedCard {
                    url: shared(&card.url),
                    site: shared(&card.site),
                    title: non_empty(&card.title),
                    description: non_empty(&card.description),
                })
                .collect(),
            reactions: row.reactions.as_ref().map(|bar| PreparedReactions {
                label: shared(&bar.a11y_label),
                chips: bar
                    .chips
                    .iter()
                    .map(|chip| {
                        let known = catalog().lookup(&chip.emoji);
                        let name: SharedString = known.map_or_else(
                            || shared(&chip.emoji),
                            |e| SharedString::from(e.name.clone()),
                        );
                        // The tooltip calls it by its first shortcode (":party-popper:"), or
                        // the characters quoted for an emoji the build doesn't know (§8.8.5).
                        let shortcode: SharedString =
                            known.and_then(|e| e.shortcodes.first()).map_or_else(
                                || format!("\u{201c}{}\u{201d}", chip.emoji).into(),
                                |code| SharedString::from(code.to_string()),
                            );
                        let counted = (
                            reactors::counted(chip.count, &shortcode).into(),
                            reactors::counted(chip.count, &name).into(),
                        );
                        PreparedChip {
                            emoji: shared(&chip.emoji),
                            name,
                            counted,
                            count: chip.count,
                            mine: chip.mine,
                            toggles: chip.toggles,
                        }
                    })
                    .collect(),
                add: match &bar.add {
                    AddReaction::Offered => PreparedAdd::Offered,
                    AddReaction::Full { why } => PreparedAdd::Full(shared(why)),
                    AddReaction::NotAllowed => PreparedAdd::None,
                },
            }),
            thread: row.thread.as_ref().map(|thread| PreparedThread {
                channel: thread.thread,
                faces: thread.faces.iter().map(person).collect(),
                count: shared(&thread.count_label),
                last: shared(&thread.last_label),
                label: shared(&thread.a11y_label),
            }),
            note: row.state.note().map(SharedString::new_static),
        }
    }
}

/// A system message, put together.
pub struct PreparedSystem {
    pub id: SharedString,
    pub event: kizuna_client_view::channel::SystemEvent,
    pub text: SystemText,
    /// The messages its links jump to, in order.
    pub links: Vec<MessageId>,
    pub time: SharedString,
    pub label: SharedString,
}

impl PreparedSystem {
    fn new(row: &SystemRow) -> Self {
        let mut links = Vec::new();
        let pieces: Vec<SystemPiece> = row
            .parts
            .iter()
            .map(|part| match part {
                SystemPart::Name { name, .. } => SystemPiece::Name(shared(name)),
                SystemPart::Text(text) => SystemPiece::Text(shared(text)),
                SystemPart::Link { message, text } => {
                    links.push(*message);
                    SystemPiece::Link(shared(text))
                }
            })
            .collect();
        Self {
            id: row_id(row.key),
            event: row.event,
            text: SystemText::new(&pieces),
            links,
            time: shared(&row.time.label),
            label: shared(&row.a11y_label),
        }
    }
}

/// The id a row's parts are kept under: its key, as text (made once, when the row is put
/// together).
fn row_id(key: RowKey) -> SharedString {
    match key {
        RowKey::Top => SharedString::new_static("top"),
        RowKey::Day(day) => format!("day-{day}").into(),
        RowKey::NewMessages => SharedString::new_static("new-messages"),
        RowKey::Message(id) => format!("m-{id}").into(),
        RowKey::Local(local) => format!("l-{local}").into(),
    }
}

/// The kit's person for a face.
fn person(face: &Face) -> Person {
    let person = Person::new(&face.id.to_string(), shared(&face.name));
    if face.you { person.you() } else { person }
}

fn shared(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// `text`, unless it is empty.
fn non_empty(text: &str) -> Option<SharedString> {
    (!text.is_empty()).then(|| shared(text))
}
