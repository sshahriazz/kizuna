//! A formatted body as written (F-C31): its plain text as the server
//! writes it, plain stays plain, the server's rules and words, and the
//! render form its row shows.

use kizuna_contract_messaging::formatting;

use super::*;
use crate::backend::{Id, PersonId, messages};

const ADA: u128 = 7;

fn ada() -> PersonId {
    Id::from_u128(ADA)
}

fn line(kind: LineKind, spans: Vec<Span>) -> FormattedLine {
    FormattedLine { kind, spans }
}

fn bold(t: &str) -> Span {
    marked(t, |m| m.bold = true)
}

/// A blank line, bold words, a bulleted item naming Ada, a quote, a line
/// of code and a blank line again.
fn written() -> Formatted {
    Formatted {
        lines: vec![
            FormattedLine::paragraph(vec![text("  ")]),
            FormattedLine::paragraph(vec![
                bold("Ship"),
                text(" it "),
                link("here", "https://kizuna.chat"),
            ]),
            line(
                LineKind::Bullet { indent: 1 },
                vec![text("ask "), Span::Mention(Mention::Person(ada()))],
            ),
            line(LineKind::Quote, vec![text("done is done")]),
            line(
                LineKind::Code {
                    lang: "rust".into(),
                },
                vec![text("let x = 1;")],
            ),
            FormattedLine::paragraph(Vec::new()),
        ],
    }
}

#[test]
fn its_text_is_the_server_s_blank_ends_dropped() {
    let f = written();
    let ada = ada();
    assert_eq!(
        f.text(),
        format!("Ship it here\nask <@{ada}>\ndone is done\nlet x = 1;")
    );
    assert_eq!(f.trimmed().lines.len(), 4);
    let checked = f.checked(false).expect("passes the rules");
    assert_eq!(checked.text, f.text(), "the server writes the same text");
    assert_eq!(checked.rich, Some(f.rich()));
    let tokens = Formatted {
        lines: vec![FormattedLine::paragraph(vec![
            Span::Mention(Mention::Role(Id::from_u128(2))),
            Span::Mention(Mention::Channel(Id::from_u128(3))),
            Span::Mention(Mention::Here),
            Span::Mention(Mention::Everyone),
        ])],
    };
    assert_eq!(
        tokens.checked(false).map(|c| c.text),
        Ok(tokens.text()),
        "each mention's token, as the server writes it"
    );
}

#[test]
fn plain_paragraphs_go_as_plain_words() {
    let plain = Formatted {
        lines: vec![
            FormattedLine::paragraph(vec![text(" hi "), Span::Mention(Mention::Here)]),
            FormattedLine::paragraph(vec![marked("all", |m| m.link = Some(String::new()))]),
        ],
    };
    assert!(plain.is_plain(), "mentions and an empty link are plain");
    assert_eq!(plain.checked(false).map(|c| c.rich), Ok(None));
    assert_eq!(
        words_to_send("ignored", Some(plain.clone()), false),
        Ok(("hi <!here>\nall".to_owned(), None))
    );
    assert_eq!(plain.body(), Body::plain(plain.text()));
    assert!(!written().is_plain());
    let quote = Formatted {
        lines: vec![line(LineKind::Quote, vec![text("hi")])],
    };
    assert!(!quote.is_plain(), "a quote is formatting");
}

#[test]
fn the_server_s_rules_and_words() {
    let one = |l: FormattedLine| Formatted { lines: vec![l] };
    let bad_link = one(FormattedLine::paragraph(vec![link(
        "x",
        "javascript:alert(1)",
    )]));
    assert_eq!(bad_link.check(), Err(formatting::BAD_LINK));
    let deep = one(line(LineKind::Numbered { indent: 3 }, vec![text("x")]));
    assert_eq!(deep.check(), Err(formatting::BAD_FORMAT));
    let mention_in_code = one(line(
        LineKind::Code {
            lang: String::new(),
        },
        vec![Span::Mention(Mention::Here)],
    ));
    assert_eq!(mention_in_code.check(), Err(formatting::BAD_FORMAT));
    let blank = one(FormattedLine::paragraph(vec![text("  ")]));
    assert_eq!(blank.check(), Err(messages::EMPTY_BODY));
    assert_eq!(
        words_to_send("", Some(blank), true),
        Ok((String::new(), None)),
        "a send with files may have no words"
    );
    // Marks on code go plain, as code is.
    let marked_code = one(line(
        LineKind::Code {
            lang: String::new(),
        },
        vec![bold("x")],
    ));
    assert_eq!(marked_code.check(), Ok(()));

    // Without formatting: the body rule.
    assert_eq!(words_to_send(" hi ", None, false), Ok(("hi".into(), None)));
    assert_eq!(words_to_send(" ", None, false), Err(messages::EMPTY_BODY));
    assert_eq!(words_to_send(" ", None, true), Ok((String::new(), None)));

    // Formatted: sent trimmed, with the server's text.
    let f = written();
    assert_eq!(
        words_to_send("ignored", Some(f.clone()), false),
        Ok((f.text(), Some(f.trimmed())))
    );
}

#[test]
fn its_row_shows_it_formatted() {
    let body = written().body();
    assert_eq!(body.text(), written().text());
    let blocks = body.form().blocks();
    assert!(
        matches!(blocks.first(), Some(Block::Paragraph(spans)) if spans.first() == Some(&bold("Ship"))),
        "{blocks:?}"
    );
    assert!(blocks.iter().any(|b| matches!(
        b,
        Block::Item {
            marker: Marker::Bullet,
            indent: 1,
            ..
        }
    )));
    assert!(blocks.iter().any(|b| matches!(b, Block::Quote(_))));
    assert!(blocks.iter().any(|b| matches!(
        b,
        Block::Code { lang, text } if lang == "rust" && text == "let x = 1;"
    )));
    assert_eq!(
        body.form().mentions().copied().collect::<Vec<_>>(),
        [Mention::Person(ada())]
    );
}
