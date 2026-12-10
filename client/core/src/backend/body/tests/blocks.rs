//! Formatted bodies, built line by line: runs and their marks, list
//! numbers per level, quote and code lines grouped.

use super::*;
use crate::backend::Id;

#[test]
fn runs_keep_their_marks_and_links() {
    let ada = Id::from_u128(7);
    let form = built(|b| {
        b.line(Line::Paragraph);
        b.text("Ship ", &Marks::default());
        b.text("it", &with(|m| m.bold = true));
        b.text(" now", &with(|m| m.bold = true));
        b.text(" ", &Marks::default());
        b.mention(Mention::Person(ada));
        b.text(" see ", &Marks::default());
        b.text(
            "the notes",
            &with(|m| m.link = Some("https://kizuna.app".into())),
        );
        b.text(" ", &Marks::default());
        b.text("x = 1", &with(|m| m.code = true));
    });
    assert_eq!(
        form.blocks(),
        [Block::Paragraph(vec![
            text("Ship "),
            marked("it now", |m| m.bold = true),
            text(" "),
            Span::Mention(Mention::Person(ada)),
            text(" see "),
            link("the notes", "https://kizuna.app"),
            text(" "),
            marked("x = 1", |m| m.code = true),
        ])]
    );
    assert_eq!(
        form.mentions().copied().collect::<Vec<_>>(),
        [Mention::Person(ada)]
    );
}

#[test]
fn links_written_in_runs_keep_the_runs_marks() {
    let form = built(|b| {
        b.text("read https://kizuna.app/a!", &with(|m| m.italic = true));
    });
    assert_eq!(
        form.blocks(),
        [Block::Paragraph(vec![
            marked("read ", |m| m.italic = true),
            marked("https://kizuna.app/a", |m| {
                m.italic = true;
                m.link = Some("https://kizuna.app/a".into());
            }),
            marked("!", |m| m.italic = true),
        ])]
    );
    // Not in code or a spoiler, and a link keeps its own target.
    for marks in [
        with(|m| m.code = true),
        with(|m| m.spoiler = true),
        with(|m| m.link = Some("https://elsewhere.example".into())),
    ] {
        let form = built(|b| b.text("https://kizuna.app/a", &marks));
        assert_eq!(
            form.blocks(),
            [Block::Paragraph(vec![Span::Text {
                text: "https://kizuna.app/a".into(),
                marks: marks.clone(),
            }])],
            "{marks:?}"
        );
    }
}

#[test]
fn list_items_count_per_level() {
    let form = built(|b| {
        for (kind, words) in [
            (Line::Ordered { indent: 0 }, "a"),
            (Line::Ordered { indent: 0 }, "b"),
            (Line::Ordered { indent: 1 }, "b.1"),
            (Line::Ordered { indent: 1 }, "b.2"),
            (Line::Bullet { indent: 2 }, "deep"),
            (Line::Ordered { indent: 0 }, "c"),
            (Line::Ordered { indent: 1 }, "c.1"),
            (Line::Bullet { indent: 0 }, "x"),
            (Line::Ordered { indent: 0 }, "y"),
            (Line::Paragraph, "p"),
            (Line::Ordered { indent: 0 }, "z"),
            (Line::Ordered { indent: u8::MAX }, "too deep"),
        ] {
            b.line(kind);
            b.text(words, &Marks::default());
        }
    });
    let item = |marker, indent, words: &str| Block::Item {
        marker,
        indent,
        spans: vec![text(words)],
    };
    assert_eq!(
        form.blocks(),
        [
            item(Marker::Number(1), 0, "a"),
            item(Marker::Number(2), 0, "b"),
            item(Marker::Number(1), 1, "b.1"),
            item(Marker::Number(2), 1, "b.2"),
            item(Marker::Bullet, 2, "deep"),
            item(Marker::Number(3), 0, "c"),
            item(Marker::Number(1), 1, "c.1"),
            item(Marker::Bullet, 0, "x"),
            item(Marker::Number(1), 0, "y"),
            Block::Paragraph(vec![text("p")]),
            item(Marker::Number(1), 0, "z"),
            item(Marker::Number(1), 2, "too deep"),
        ]
    );
}

#[test]
fn quote_lines_and_code_lines_are_one_block_each() {
    let ada = Id::from_u128(7);
    let form = built(|b| {
        b.line(Line::Quote);
        b.text("one", &Marks::default());
        b.line(Line::Quote);
        b.mention(Mention::Person(ada));
        b.text(" two", &with(|m| m.bold = true));
        b.line(Line::Paragraph);
        b.line(Line::Quote);
        b.text("three", &Marks::default());
        b.line(Line::Code {
            lang: String::new(),
        });
        b.text("fn main() {", &Marks::default());
        b.line(Line::Code {
            lang: "rust".into(),
        });
        // A code line is plain text: no marks, links or mentions.
        b.text(
            "\tlet x = 1; // https://kizuna.app",
            &with(|m| m.bold = true),
        );
        b.mention(Mention::Here);
        b.line(Line::Code { lang: "go".into() });
        b.line(Line::Code {
            lang: String::new(),
        });
        b.text("}", &Marks::default());
        b.line(Line::Paragraph);
        b.text("after", &Marks::default());
        b.line(Line::Code {
            lang: "x".repeat(1_000),
        });
        b.text("again", &Marks::default());
    });
    assert_eq!(
        form.blocks(),
        [
            Block::Quote(vec![
                vec![text("one")],
                vec![
                    Span::Mention(Mention::Person(ada)),
                    marked(" two", |m| m.bold = true),
                ],
            ]),
            Block::Paragraph(vec![]),
            Block::Quote(vec![vec![text("three")]]),
            Block::Code {
                lang: "rust".into(),
                text: "fn main() {\n\tlet x = 1; // https://kizuna.app\n\n}".into(),
            },
            Block::Paragraph(vec![text("after")]),
            Block::Code {
                lang: "x".repeat(32),
                text: "again".into(),
            },
        ]
    );
    assert_eq!(
        form.mentions().copied().collect::<Vec<_>>(),
        [Mention::Person(ada)],
        "code holds no mention"
    );
}

#[test]
fn text_before_any_line_is_a_paragraph() {
    let form = built(|b| b.text("hi", &Marks::default()));
    assert_eq!(form.blocks(), [Block::Paragraph(vec![text("hi")])]);
    assert!(built(|_| {}).is_empty());
    assert!(!form.is_cut());
}
