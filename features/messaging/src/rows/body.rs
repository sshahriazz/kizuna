//! A message's render form (`kizuna_client_view::body`) as the kit's body blocks, put together
//! once per message ([`super::cache`]): each span a run with its marks, each mention its words
//! from the row ("@Mei Chen", "#design"), drawn as the kit's pill.

use std::sync::Arc;

use gpui::SharedString;
use kizuna_client_view::body::{Block, BodyForm, Marker, Mention, Span};
use kizuna_client_view::channel::MentionName;
use kizuna_session::SOMEONE;
use kizuna_ui_kit::message::{BodyBlock, BodyLine, ItemMarker, Marks, Run};

/// The blocks of `form`, mentions named from `names`.
pub fn blocks(form: &BodyForm, names: &[MentionName]) -> Arc<[BodyBlock]> {
    let runs = |spans: &[Span]| spans.iter().map(|s| run(s, names)).collect::<Vec<_>>();
    form.blocks()
        .iter()
        .map(|block| match block {
            Block::Paragraph(spans) => BodyBlock::line(&runs(spans)),
            Block::Item {
                marker,
                indent,
                spans,
            } => {
                let marker = match marker {
                    Marker::Bullet => ItemMarker::Bullet,
                    Marker::Number(n) => ItemMarker::Number(*n),
                };
                BodyBlock::item(marker, *indent, &runs(spans))
            }
            Block::Quote(lines) => {
                BodyBlock::Quote(lines.iter().map(|l| BodyLine::new(&runs(l))).collect())
            }
            Block::Code { lang, text } => BodyBlock::Code {
                lang: SharedString::from(lang.clone()),
                text: SharedString::from(text.clone()),
            },
        })
        .collect()
}

/// The emoji of a body that is only emoji (none otherwise).
pub fn only_emoji(form: &BodyForm) -> Arc<[SharedString]> {
    form.only_emoji()
        .iter()
        .map(|e| SharedString::from(e.clone()))
        .collect()
}

/// One span as a run.
fn run(span: &Span, names: &[MentionName]) -> Run {
    match span {
        Span::Text { text, marks } => Run {
            text: SharedString::from(text.clone()),
            marks: Marks {
                bold: marks.bold,
                italic: marks.italic,
                strike: marks.strike,
                code: marks.code,
                spoiler: marks.spoiler,
                mention: false,
                link: marks.link.clone().map(SharedString::from),
            },
        },
        Span::Mention(mention) => Run {
            text: words(*mention, names),
            marks: Marks {
                mention: true,
                ..Marks::default()
            },
        },
    }
}

/// What a mention says: the row's words for it, else "@Someone".
fn words(mention: Mention, names: &[MentionName]) -> SharedString {
    names.iter().find(|n| n.mention == mention).map_or_else(
        || format!("@{SOMEONE}").into(),
        |n| SharedString::from(n.words.clone()),
    )
}
