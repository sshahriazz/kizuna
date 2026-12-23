//! From the editor's model to the wire to the render form (C31): what a
//! person formats in the composer (`kizuna-rich-text`) is what every
//! reader's row draws, less the names on mention pills (the wire carries
//! ids; the row names them).

use kizuna_client_core::backend::body::{Block, BodyForm, Marker, Marks, Mention, Span};
use kizuna_client_core::backend::{ChannelId, PersonId, RoleId};
use kizuna_contract_messaging::inline::Node;
use kizuna_contract_messaging::{
    self as messaging, BlockKind, Inline, MentionKind, MentionNode, RichText, formatting,
};
use kizuna_rich_text::{self as editor, Document, Fragment, ListKind, Mark};

use super::rich_bodies::read;

const ADA: &str = "01934f2a-7c10-7d3e-9abc-001122334455";
const LAUNCH: &str = "0193bbbb-0000-7000-8000-000000000002";
const DESIGN: &str = "0193cccc-0000-7000-8000-000000000003";

/// What the composer sends: the editor's lines as the wire's blocks.
fn to_wire(fragment: &Fragment) -> RichText {
    let blocks = fragment
        .lines
        .iter()
        .map(|line| {
            let (kind, indent, lang) = match &line.block {
                editor::Block::Paragraph => (BlockKind::Paragraph, 0, ""),
                editor::Block::List { kind, indent } => match kind {
                    ListKind::Bullet => (BlockKind::Bullet, *indent, ""),
                    ListKind::Ordered => (BlockKind::Ordered, *indent, ""),
                },
                editor::Block::Quote => (BlockKind::Quote, 0, ""),
                editor::Block::Code { lang } => (BlockKind::Code, 0, lang.as_str()),
            };
            messaging::Block {
                indent: u32::from(indent),
                lang: lang.into(),
                ..formatting::block(kind, line.inlines.iter().map(inline).collect())
            }
        })
        .collect();
    RichText { blocks }
}

/// One of the editor's inlines as the wire's.
fn inline(inline: &editor::Inline) -> Inline {
    match inline {
        editor::Inline::Text { text, marks } => formatting::run(text, |r| {
            r.bold = marks.bold;
            r.italic = marks.italic;
            r.strike = marks.strike;
            r.code = marks.code;
            r.spoiler = marks.spoiler;
            r.link = marks.link.clone().unwrap_or_default();
        }),
        editor::Inline::Mention(m) => {
            let (kind, id) = match m.kind {
                editor::MentionKind::User => (
                    MentionKind::User,
                    PersonId::parse(&m.id).map(PersonId::to_wire),
                ),
                editor::MentionKind::Channel => (
                    MentionKind::Channel,
                    ChannelId::parse(&m.id).map(ChannelId::to_wire),
                ),
                editor::MentionKind::Role => {
                    (MentionKind::Role, RoleId::parse(&m.id).map(RoleId::to_wire))
                }
                editor::MentionKind::Here => (MentionKind::Here, Ok(Vec::new())),
                editor::MentionKind::Everyone => (MentionKind::Everyone, Ok(Vec::new())),
            };
            Inline {
                node: Some(Node::Mention(MentionNode {
                    kind: kind.into(),
                    id: id.unwrap(),
                })),
            }
        }
    }
}

/// The render form in the editor's terms (mentions without their names).
fn to_editor(form: &BodyForm) -> Fragment {
    let mut lines = Vec::new();
    for block in form.blocks() {
        match block {
            Block::Paragraph(spans) => lines.push(line(editor::Block::Paragraph, spans)),
            Block::Item {
                marker,
                indent,
                spans,
            } => {
                let kind = match marker {
                    Marker::Bullet => ListKind::Bullet,
                    Marker::Number(_) => ListKind::Ordered,
                };
                let indent = *indent;
                lines.push(line(editor::Block::List { kind, indent }, spans));
            }
            Block::Quote(quoted) => {
                lines.extend(quoted.iter().map(|spans| line(editor::Block::Quote, spans)));
            }
            Block::Code { lang, text } => {
                for code in text.split('\n') {
                    let lang = lang.clone();
                    let mut line = editor::Line::new(editor::Block::Code { lang });
                    line.push_text(code, &editor::Marks::default());
                    lines.push(line);
                }
            }
        }
    }
    Fragment { lines }
}

/// An editor line of `block` holding `spans`.
fn line(block: editor::Block, spans: &[Span]) -> editor::Line {
    let mut out = editor::Line::new(block);
    for span in spans {
        match span {
            Span::Text { text, marks } => out.push_text(text, &editor_marks(marks)),
            Span::Mention(Mention::Person(id)) => {
                out.push_mention(editor::Mention::user(id.to_string(), ""));
            }
            Span::Mention(Mention::Channel(id)) => {
                out.push_mention(editor::Mention::channel(id.to_string(), ""));
            }
            Span::Mention(Mention::Role(id)) => {
                out.push_mention(editor::Mention::role(id.to_string(), ""));
            }
            Span::Mention(Mention::Here) => out.push_mention(editor::Mention::here()),
            Span::Mention(Mention::Everyone) => out.push_mention(editor::Mention::everyone()),
        }
    }
    out
}

fn editor_marks(marks: &Marks) -> editor::Marks {
    editor::Marks {
        bold: marks.bold,
        italic: marks.italic,
        strike: marks.strike,
        code: marks.code,
        spoiler: marks.spoiler,
        link: marks.link.clone(),
    }
}

/// `fragment` with its mentions' names taken off.
fn unnamed(mut fragment: Fragment) -> Fragment {
    for line in &mut fragment.lines {
        for inline in &mut line.inlines {
            if let editor::Inline::Mention(m) = inline {
                m.label.clear();
            }
        }
    }
    fragment
}

/// An editor line of `block` holding text with marks.
fn written(block: editor::Block, texts: &[(&str, &editor::Marks)]) -> editor::Line {
    let mut line = editor::Line::new(block);
    for (text, marks) in texts {
        line.push_text(text, marks);
    }
    line
}

/// `fragment` through the editor, the server and the wire: its render form.
fn read_back(fragment: &Fragment) -> (Fragment, BodyForm) {
    let edited = Document::from_fragment(fragment).to_fragment().trimmed();
    let asked = messaging::Body {
        text: String::new(),
        rich: Some(to_wire(&edited)),
    };
    let stored = formatting::checked(Some(&asked), false).expect("the server takes it");
    let body = read(stored.clone()).expect("a message");
    assert_eq!(body.text(), stored.text);
    (edited, body.form().clone())
}

#[test]
fn what_the_editor_formats_every_reader_sees() {
    let plain = editor::Marks::default();
    let bold = plain.clone().with(Mark::Bold);
    let gone = plain.clone().with(Mark::Italic).with(Mark::Strike);
    let code = plain.clone().with(Mark::Code);
    let spoiler = plain.clone().with(Mark::Spoiler);
    let notes = editor::Marks {
        link: Some("https://kizuna.app/notes".into()),
        ..plain.clone()
    };
    let mail = editor::Marks {
        link: Some("mailto:ada@kizuna.app".into()),
        ..bold.clone()
    };
    let list = |kind, indent| editor::Block::List { kind, indent };
    let rust = || editor::Block::Code {
        lang: "rust".into(),
    };

    let mut first = written(
        editor::Block::Paragraph,
        &[("Ship ", &plain), ("it", &bold)],
    );
    first.push_text(" with ", &plain);
    first.push_mention(editor::Mention::user(ADA, "Ada"));
    for (text, marks) in [
        (": ", &plain),
        ("the notes", &notes),
        (", ", &plain),
        ("mail", &mail),
        (" ", &plain),
        ("secret", &spoiler),
        (" ", &plain),
        ("gone", &gone),
        (" ", &plain),
        ("x = 1", &code),
    ] {
        first.push_text(text, marks);
    }
    let mut quoted = written(editor::Block::Quote, &[("quoted in ", &plain)]);
    quoted.push_mention(editor::Mention::channel(LAUNCH, "launch"));
    let mut asked = written(editor::Block::Paragraph, &[("done ", &plain)]);
    asked.push_mention(editor::Mention::role(DESIGN, "Design"));
    asked.push_mention(editor::Mention::here());
    asked.push_mention(editor::Mention::everyone());
    let fragment = Fragment {
        lines: vec![
            first,
            written(list(ListKind::Bullet, 0), &[("one", &plain)]),
            written(
                list(ListKind::Bullet, 1),
                &[("nested ", &plain), ("deep", &bold)],
            ),
            written(list(ListKind::Bullet, 2), &[("deepest", &plain)]),
            written(list(ListKind::Ordered, 0), &[("first", &plain)]),
            written(list(ListKind::Ordered, 0), &[("second", &plain)]),
            quoted,
            written(editor::Block::Quote, &[("said", &gone)]),
            editor::Line::new(editor::Block::Paragraph),
            written(rust(), &[("fn main() {", &plain)]),
            editor::Line::new(rust()),
            written(rust(), &[("\tprintln!(\"hi\");", &plain)]),
            written(rust(), &[("}", &plain)]),
            asked,
        ],
    };

    let (edited, form) = read_back(&fragment);
    assert_eq!(unnamed(to_editor(&form)), unnamed(edited));
    let numbers: Vec<_> = form
        .blocks()
        .iter()
        .filter_map(|b| match b {
            Block::Item {
                marker: Marker::Number(n),
                ..
            } => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [1, 2]);
    assert_eq!(
        form.mentions().copied().collect::<Vec<_>>(),
        [
            Mention::Person(PersonId::parse(ADA).unwrap()),
            Mention::Channel(ChannelId::parse(LAUNCH).unwrap()),
            Mention::Role(RoleId::parse(DESIGN).unwrap()),
            Mention::Here,
            Mention::Everyone,
        ]
    );
}

#[test]
fn plain_words_from_the_editor_read_the_same() {
    let fragment = Fragment::from_plain("hi there\n\nsecond line");
    let (edited, form) = read_back(&fragment);
    assert_eq!(to_editor(&form), edited);
}
