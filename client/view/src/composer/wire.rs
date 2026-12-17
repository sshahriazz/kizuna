//! The editor's text as the engine's intents, and a message back as the
//! editor's text (F-C31's formatted sends and edits).
//!
//! - **Out:** the editor's [`Fragment`] becomes a [`Formatted`] body, line
//!   by line, mark by mark; a mention chip by its id. The engine checks it
//!   with the server's rules and sends a plain one as plain text
//!   ([`words_to_send`](kizuna_client_core::backend::words_to_send)), so
//!   nothing is checked twice here.
//! - **Back:** a message to edit becomes a [`Fragment`] for the editor
//!   from its render form. What the editor has no chip for (a role,
//!   @here, @channel) comes back as its words, so the edit sends it as
//!   words: F-S5.

use kizuna_client_core::backend::body::{
    Block as FormBlock, BodyForm, Marker, Marks as FormMarks, Mention as FormMention, Span,
};
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, Formatted, FormattedLine, LineKind, MessageId, PersonId, SendOptions,
    WorkspaceId,
};
use kizuna_client_engine::{Intent, MessagingIntent};
use kizuna_rich_text::{Block, Fragment, Inline, Line, ListKind, Marks, Mention, MentionKind};

/// The words "@here" and "@channel" stand for in an edit (no chip yet).
const HERE: &str = "@here";
const EVERYONE: &str = "@channel";
/// A role mention in an edit (no chip yet; its name comes with S11).
const ROLE: &str = "@role";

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

/// Names for the chips of a message read back: a person's and a channel's
/// (`None`: not known here; the chip shows its id's words).
pub trait Names {
    fn person(&self, id: PersonId) -> String;
    fn channel(&self, id: ChannelId) -> Option<String>;
}

fn spans_in(line: &mut Line, spans: &[Span], names: &impl Names) {
    for span in spans {
        match span {
            Span::Text { text, marks } => line.push_text(text, &marks_in(marks)),
            Span::Mention(FormMention::Person(id)) => {
                line.push_mention(Mention::user(id.to_string(), names.person(*id)));
            }
            Span::Mention(FormMention::Channel(id)) => match names.channel(*id) {
                Some(name) => line.push_mention(Mention::channel(id.to_string(), name)),
                None => line.push_text(&format!("<#{id}>"), &Marks::default()),
            },
            Span::Mention(FormMention::Role(_)) => line.push_text(ROLE, &Marks::default()),
            Span::Mention(FormMention::Here) => line.push_text(HERE, &Marks::default()),
            Span::Mention(FormMention::Everyone) => line.push_text(EVERYONE, &Marks::default()),
        }
    }
}

/// Whether the editor can hold a message's words as they are, so saving an edit keeps them:
/// not while they mention a role, @here or @channel, or a channel not known here (the editor
/// would turn those into plain words, and the edit would lose them).
#[must_use]
pub fn editable(form: &BodyForm, names: &impl Names) -> bool {
    let keeps = |spans: &[Span]| {
        spans.iter().all(|span| match span {
            Span::Text { .. } | Span::Mention(FormMention::Person(_)) => true,
            Span::Mention(FormMention::Channel(id)) => names.channel(*id).is_some(),
            Span::Mention(FormMention::Role(_) | FormMention::Here | FormMention::Everyone) => {
                false
            }
        })
    };
    form.blocks().iter().all(|block| match block {
        FormBlock::Paragraph(spans) | FormBlock::Item { spans, .. } => keeps(spans),
        FormBlock::Quote(quoted) => quoted.iter().all(|spans| keeps(spans)),
        FormBlock::Code { .. } => true,
    })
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
