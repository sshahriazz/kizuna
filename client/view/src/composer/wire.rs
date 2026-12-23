//! The editor's text as the engine's intents, and a message back as the
//! editor's text (F-C31's formatted sends and edits).
//!
//! - **Out:** the editor's [`Fragment`] becomes a [`Formatted`] body, line
//!   by line, mark by mark; a mention chip by its id. The engine checks it
//!   with the server's rules and sends a plain one as plain text
//!   ([`words_to_send`](kizuna_client_core::backend::words_to_send)), so
//!   nothing is checked twice here.
//! - **Back:** a message to edit becomes a [`Fragment`] for the editor
//!   from its render form, every mention a chip with its id, so saving
//!   sends back exactly what it mentioned (a role or a channel not known
//!   here too).

use crate::channel::words as pills;
use kizuna_client_core::backend::body::{
    Block as FormBlock, BodyForm, Marker, Marks as FormMarks, Mention as FormMention, Span,
};
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, Formatted, FormattedLine, LineKind, MessageId, PersonId, RoleId,
    SendOptions, WorkspaceId,
};
use kizuna_client_engine::{Intent, MessagingIntent};
use kizuna_rich_text::{Block, Fragment, Inline, Line, ListKind, Marks, Mention, MentionKind};

fn marks_out(marks: &Marks) -> FormMarks {
    FormMarks {
        bold: marks.bold,
        italic: marks.italic,
        strike: marks.strike,
        code: marks.code,
        spoiler: marks.spoiler,
        link: marks.link.clone(),
    }
}

fn marks_in(marks: &FormMarks) -> Marks {
    Marks {
        bold: marks.bold,
        italic: marks.italic,
        strike: marks.strike,
        code: marks.code,
        spoiler: marks.spoiler,
        link: marks.link.clone(),
    }
}

/// A chip as the body's mention, by its id; a chip whose id isn't one
/// (pasted from elsewhere) goes as its words.
fn mention_out(mention: &Mention) -> Span {
    let by_id = match mention.kind {
        MentionKind::User => mention.id.parse::<PersonId>().ok().map(FormMention::Person),
        MentionKind::Channel => mention
            .id
            .parse::<ChannelId>()
            .ok()
            .map(FormMention::Channel),
        MentionKind::Role => mention.id.parse::<RoleId>().ok().map(FormMention::Role),
        MentionKind::Here => Some(FormMention::Here),
        MentionKind::Everyone => Some(FormMention::Everyone),
    };
    by_id.map_or_else(
        || Span::Text {
            text: mention.display(),
            marks: FormMarks::default(),
        },
        Span::Mention,
    )
}

fn kind_out(block: &Block) -> LineKind {
    match block {
        Block::Paragraph => LineKind::Paragraph,
        Block::List {
            kind: ListKind::Bullet,
            indent,
        } => LineKind::Bullet { indent: *indent },
        Block::List {
            kind: ListKind::Ordered,
            indent,
        } => LineKind::Numbered { indent: *indent },
        Block::Quote => LineKind::Quote,
        Block::Code { lang } => LineKind::Code { lang: lang.clone() },
    }
}

/// The editor's text as a formatted body.
#[must_use]
pub fn formatted(fragment: &Fragment) -> Formatted {
    Formatted {
        lines: fragment
            .lines
            .iter()
            .map(|line| FormattedLine {
                kind: kind_out(&line.block),
                spans: line
                    .inlines
                    .iter()
                    .map(|inline| match inline {
                        Inline::Text { text, marks } => Span::Text {
                            text: text.clone(),
                            marks: marks_out(marks),
                        },
                        Inline::Mention(m) => mention_out(m),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Sends the editor's text (and the tray's files) to `channel` of
/// `workspace` (`None`: a direct message), as a reply to `reply_to` if
/// given. `written_at_ms`: the host's wall clock.
#[must_use]
pub fn send(
    workspace: Option<WorkspaceId>,
    channel: ChannelId,
    fragment: &Fragment,
    files: Vec<AttachmentId>,
    reply_to: Option<MessageId>,
    written_at_ms: i64,
) -> Intent {
    let formatted = formatted(fragment);
    Intent::Messaging(MessagingIntent::Send {
        workspace,
        channel,
        text: formatted.text(),
        options: SendOptions {
            reply_to,
            files,
            formatted: Some(formatted),
            ..SendOptions::default()
        },
        written_at_ms,
    })
}

/// Changes message `message` of `channel` to the editor's text.
#[must_use]
pub fn edit(channel: ChannelId, message: MessageId, fragment: &Fragment) -> Intent {
    let formatted = formatted(fragment);
    Intent::Messaging(MessagingIntent::Edit {
        channel,
        message,
        text: formatted.text(),
        formatted: Some(formatted),
    })
}

/// Names for the chips of a message read back: a person's, a channel's and
/// a role's (`None`: not known here; the chip says so, as the message does).
pub trait Names {
    fn person(&self, id: PersonId) -> String;
    fn channel(&self, id: ChannelId) -> Option<String>;
    fn role(&self, id: RoleId) -> Option<String>;
}

/// An unknown channel's or role's pill words (the message list's), as a
/// chip's label: without the sigil the chip adds.
fn unknown(pill: &str) -> String {
    pill.trim_start_matches(['#', '@']).to_owned()
}

fn spans_in(line: &mut Line, spans: &[Span], names: &impl Names) {
    for span in spans {
        match span {
            Span::Text { text, marks } => line.push_text(text, &marks_in(marks)),
            Span::Mention(FormMention::Person(id)) => {
                line.push_mention(Mention::user(id.to_string(), names.person(*id)));
            }
            Span::Mention(FormMention::Channel(id)) => {
                let name = names.channel(*id);
                let name = name.unwrap_or_else(|| unknown(pills::UNKNOWN_CHANNEL));
                line.push_mention(Mention::channel(id.to_string(), name));
            }
            Span::Mention(FormMention::Role(id)) => {
                let name = names.role(*id);
                let name = name.unwrap_or_else(|| unknown(pills::UNKNOWN_ROLE));
                line.push_mention(Mention::role(id.to_string(), name));
            }
            Span::Mention(FormMention::Here) => line.push_mention(Mention::here()),
            Span::Mention(FormMention::Everyone) => line.push_mention(Mention::everyone()),
        }
    }
}

/// A message's words as the editor's text, to edit them.
#[must_use]
pub fn fragment(form: &BodyForm, names: &impl Names) -> Fragment {
    let mut lines = Vec::new();
    for block in form.blocks() {
        match block {
            FormBlock::Paragraph(spans) => {
                let mut line = Line::new(Block::Paragraph);
                spans_in(&mut line, spans, names);
                lines.push(line);
            }
            FormBlock::Item {
                marker,
                indent,
                spans,
            } => {
                let kind = match marker {
                    Marker::Bullet => ListKind::Bullet,
                    Marker::Number(_) => ListKind::Ordered,
                };
                let mut line = Line::new(Block::List {
                    kind,
                    indent: *indent,
                });
                spans_in(&mut line, spans, names);
                lines.push(line);
            }
            FormBlock::Quote(quoted) => {
                for spans in quoted {
                    let mut line = Line::new(Block::Quote);
                    spans_in(&mut line, spans, names);
                    lines.push(line);
                }
            }
            FormBlock::Code { lang, text } => {
                for code in text.split('\n') {
                    let mut line = Line::new(Block::Code { lang: lang.clone() });
                    line.push_text(code, &Marks::default());
                    lines.push(line);
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push(Line::new(Block::Paragraph));
    }
    Fragment { lines }
}
