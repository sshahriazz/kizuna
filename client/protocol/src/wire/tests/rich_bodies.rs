//! Formatted bodies read off the wire (C31): the render form of blocks
//! the server could have written, and the plain text of any it couldn't.
//! Bounded and safe: no link but http, https or mailto, nothing past the
//! bound, no bytes that aren't UTF-8.

use kizuna_client_core::backend::body::{Block, Body, FORM_MAX, Marker, Marks, Mention, Span};
use kizuna_contract_messaging::formatting::{BLOCKS_MAX, INLINES_MAX, LINK_MAX};
use kizuna_contract_messaging::inline::Node;
use kizuna_contract_messaging::{
    self as messaging, BODY_MAX, BlockKind, Inline, MentionKind, MentionNode, Message as _,
    RichText, formatting,
};

use super::*;

const ADA: [u8; 16] = [9; 16];
const DESIGN: [u8; 16] = [1; 16];
const LAUNCH: [u8; 16] = [2; 16];

/// A message posted with `body`, as its frame's payload.
fn posted(body: messaging::Body) -> Vec<u8> {
    messaging::MessagePosted {
        message: Some(messaging::ChatMessage {
            channel_id: vec![4; 16],
            id: vec![3; 16],
            seq: 1,
            author_id: ADA.to_vec(),
            kind: messaging::MessageKind::Default.into(),
            body: Some(body),
            created_at_ms: 1,
            ..messaging::ChatMessage::default()
        }),
        quoted: None,
    }
    .encode_to_vec()
}

/// The body the app keeps of a posted message's `payload`; `None` if the
/// push is skipped.
fn read_payload(payload: &[u8]) -> Option<Body> {
    match pushed(messaging::MESSAGE_POSTED, payload)? {
        Push::MessagePosted(m, _) => m.body().cloned(),
        _ => None,
    }
}

/// The body the app keeps of a message posted with `body`.
pub(super) fn read(body: messaging::Body) -> Option<Body> {
    read_payload(&posted(body))
}

/// `blocks` as the server stores them (it writes the text).
fn stored(blocks: Vec<messaging::Block>) -> messaging::Body {
    let asked = messaging::Body {
        text: String::new(),
        rich: Some(RichText { blocks }),
    };
    formatting::checked(Some(&asked), false).expect("a body the server takes")
}

/// A run of `text` with `f`'s formatting.
fn run(text: &str, f: impl FnOnce(&mut messaging::Run)) -> Inline {
    formatting::run(text, f)
}

/// A plain run.
fn words(text: &str) -> Inline {
    formatting::run(text, |_| {})
}

/// A mention of `kind` naming `id`.
fn mention(kind: MentionKind, id: &[u8]) -> Inline {
    Inline {
        node: Some(Node::Mention(MentionNode {
            kind: kind.into(),
            id: id.to_vec(),
        })),
    }
}

/// A line of `kind` holding `inlines`.
fn line(kind: BlockKind, inlines: Vec<Inline>) -> messaging::Block {
    formatting::block(kind, inlines)
}

/// A paragraph holding `inlines`.
fn para(inlines: Vec<Inline>) -> messaging::Block {
    line(BlockKind::Paragraph, inlines)
}

/// A line of `kind`, `indent` deep, in `lang`.
fn block(kind: BlockKind, indent: u32, lang: &str, inlines: Vec<Inline>) -> messaging::Block {
    messaging::Block {
        indent,
        lang: lang.into(),
        ..line(kind, inlines)
    }
}

/// Bold text: formatting the server keeps.
fn bold(text: &str) -> Inline {
    run(text, |r| r.bold = true)
}

fn text(t: &str) -> Span {
    marked(t, |_| {})
}

fn marked(t: &str, f: impl FnOnce(&mut Marks)) -> Span {
    let mut marks = Marks::default();
    f(&mut marks);
    Span::Text {
        text: t.into(),
        marks,
    }
}

fn link(t: &str, url: &str) -> Span {
    marked(t, |m| m.link = Some(url.into()))
}

fn item(marker: Marker, indent: u8, t: &str) -> Block {
    Block::Item {
        marker,
        indent,
        spans: vec![text(t)],
    }
}

#[test]
fn formatted_bodies_are_read_into_their_form() {
    use BlockKind::{Bullet, Code, Ordered, Quote};

    let wire = stored(vec![
        para(vec![
            words("Ship "),
            bold("it"),
            words(" "),
            mention(MentionKind::User, &ADA),
            words(" read "),
            run("the notes", |r| r.link = "https://kizuna.app/notes".into()),
            words(" or "),
            run("write", |r| r.link = "mailto:ada@kizuna.app".into()),
            words(" "),
            run("secret", |r| r.spoiler = true),
            words(" "),
            run("gone", |r| {
                r.italic = true;
                r.strike = true;
            }),
            words(" "),
            run("x = 1", |r| r.code = true),
        ]),
        line(Bullet, vec![words("one")]),
        block(Bullet, 1, "", vec![words("nested")]),
        line(Ordered, vec![words("first")]),
        line(Ordered, vec![words("second")]),
        block(Ordered, 1, "", vec![words("deeper")]),
        line(
            Quote,
            vec![words("quoted "), mention(MentionKind::Here, &[])],
        ),
        line(Quote, vec![run("said", |r| r.italic = true)]),
        block(Code, 0, "rust", vec![words("fn main() {")]),
        line(Code, vec![words("\tok();")]),
        line(Code, vec![]),
        line(Code, vec![words("}")]),
        para(vec![
            mention(MentionKind::Channel, &LAUNCH),
            words(" "),
            mention(MentionKind::Role, &DESIGN),
            words(" "),
            mention(MentionKind::Everyone, &[]),
            words(" see https://kizuna.app/x."),
        ]),
    ]);
    let body = read(wire.clone()).expect("a message");
    assert_eq!(body.text(), wire.text, "the server's text, as it wrote it");
    assert_eq!(
        body.form().blocks(),
        [
            Block::Paragraph(vec![
                text("Ship "),
                marked("it", |m| m.bold = true),
                text(" "),
                Span::Mention(Mention::Person(id(&ADA))),
                text(" read "),
                link("the notes", "https://kizuna.app/notes"),
                text(" or "),
                link("write", "mailto:ada@kizuna.app"),
                text(" "),
                marked("secret", |m| m.spoiler = true),
                text(" "),
                marked("gone", |m| {
                    m.italic = true;
                    m.strike = true;
                }),
                text(" "),
                marked("x = 1", |m| m.code = true),
            ]),
            item(Marker::Bullet, 0, "one"),
            item(Marker::Bullet, 1, "nested"),
            item(Marker::Number(1), 0, "first"),
            item(Marker::Number(2), 0, "second"),
            item(Marker::Number(1), 1, "deeper"),
            Block::Quote(vec![
                vec![text("quoted "), Span::Mention(Mention::Here)],
                vec![marked("said", |m| m.italic = true)],
            ]),
            Block::Code {
                lang: "rust".into(),
                text: "fn main() {\n\tok();\n\n}".into(),
            },
            Block::Paragraph(vec![
                Span::Mention(Mention::Channel(id(&LAUNCH))),
                text(" "),
                Span::Mention(Mention::Role(id(&DESIGN))),
                text(" "),
                Span::Mention(Mention::Everyone),
                text(" see "),
                link("https://kizuna.app/x", "https://kizuna.app/x"),
                text("."),
            ]),
        ]
    );
    assert!(!body.form().is_cut());
}

#[test]
fn plain_bodies_and_plain_blocks_read_the_same() {
    let tokens = format!("hi <@{}>", Id::<()>::from_bytes(ADA));
    let plain = read(messaging::Body {
        text: tokens.clone(),
        rich: None,
    });
    assert_eq!(plain, Some(Body::plain(tokens.as_str())));
    assert_eq!(
        plain.map(|b| b.form().mentions().copied().collect::<Vec<_>>()),
        Some(vec![Mention::Person(id(&ADA))])
    );

    // Blocks without formatting are stored as text: either way, the same.
    let wire = stored(vec![
        para(vec![words("hi "), mention(MentionKind::User, &ADA)]),
        para(vec![]),
    ]);
    assert_eq!(wire.rich, None);
    assert_eq!(read(wire), Some(Body::plain(tokens.as_str())));
    let empty_blocks = messaging::Body {
        text: tokens.clone(),
        rich: Some(RichText::default()),
    };
    assert_eq!(read(empty_blocks), Some(Body::plain(tokens.as_str())));

    // Blank lines at either end are the server's to drop: the form drops
    // them too.
    let padded = messaging::Body {
        text: "hi".into(),
        rich: Some(RichText {
            blocks: vec![
                para(vec![words(" ")]),
                line(BlockKind::Quote, vec![words("hi")]),
                para(vec![]),
            ],
        }),
    };
    let form = read(padded).expect("a message").shared_form();
    assert_eq!(form.blocks(), [Block::Quote(vec![vec![text("hi")]])]);
}

/// Checks that a body of `blocks`, which the server would refuse, is
/// shown as its text.
fn shown_as_text(why: &str, blocks: Vec<messaging::Block>) {
    let said = "what the server wrote <!here>";
    let wire = messaging::Body {
        text: said.into(),
        rich: Some(RichText { blocks }),
    };
    assert_eq!(read(wire), Some(Body::plain(said)), "{why}");
}

#[test]
fn links_but_http_https_and_mailto_are_shown_as_text() {
    let too_long = format!("https://{}", "x".repeat(LINK_MAX));
    for url in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        " javascript:alert(1)",
        "data:text/html,<b>x</b>",
        "file:///etc/passwd",
        "https://kizuna.app/a b",
        "https://kizuna.app/\u{202E}",
        "https://",
        too_long.as_str(),
    ] {
        let linked = run("click", |r| r.link = url.into());
        shown_as_text(url, vec![para(vec![linked])]);
    }
}

#[test]
fn nodes_the_server_would_refuse_are_shown_as_text() {
    use BlockKind::{Bullet, Code, Ordered, Paragraph, Unspecified};

    let mut unknown_kind = para(vec![bold("it")]);
    unknown_kind.kind = 99;
    let unknown_mention = Inline {
        node: Some(Node::Mention(MentionNode {
            kind: 99,
            id: ADA.to_vec(),
        })),
    };
    for (why, refused) in [
        ("unknown kind", unknown_kind),
        ("unspecified", line(Unspecified, vec![bold("it")])),
        ("indent 3", block(Bullet, 3, "", vec![bold("it")])),
        ("indent max", block(Ordered, u32::MAX, "", vec![bold("it")])),
        (
            "indented paragraph",
            block(Paragraph, 1, "", vec![bold("it")]),
        ),
        (
            "lang on text",
            block(Paragraph, 0, "rust", vec![bold("it")]),
        ),
        ("bad lang", block(Code, 0, "Rust!", vec![words("x")])),
        (
            "long lang",
            block(Code, 0, &"x".repeat(33), vec![words("x")]),
        ),
        ("marked code", line(Code, vec![bold("x")])),
        (
            "mention in code",
            line(Code, vec![mention(MentionKind::Here, &[])]),
        ),
        (
            "short id",
            para(vec![bold("it"), mention(MentionKind::User, &[9; 15])]),
        ),
        (
            "nil id",
            para(vec![bold("it"), mention(MentionKind::User, &[0; 16])]),
        ),
        ("unknown mention", para(vec![bold("it"), unknown_mention])),
        (
            "@here with an id",
            para(vec![bold("it"), mention(MentionKind::Here, &ADA)]),
        ),
        ("no node", para(vec![bold("it"), Inline { node: None }])),
        ("empty run", para(vec![bold("it"), words("")])),
        ("control", para(vec![bold("bell\u{7}")])),
        ("hidden", para(vec![bold("a\u{200B}b")])),
        ("too long", para(vec![bold(&"a".repeat(BODY_MAX + 1))])),
        ("too many inlines", para(vec![bold("it"); INLINES_MAX + 1])),
    ] {
        shown_as_text(why, vec![refused]);
    }
    shown_as_text(
        "too many blocks",
        vec![para(vec![bold("it")]); BLOCKS_MAX + 1],
    );
}

#[test]
fn bytes_that_are_not_utf8_are_never_read() {
    let wire = stored(vec![para(vec![bold("é€😀")])]);
    let payload = posted(wire);
    assert!(read_payload(&payload).is_some(), "whole, it reads");
    // Each bent in place (the same length), so only the text is wrong.
    for (from, to) in [
        ("é".as_bytes(), [0xC3, 0x28].as_slice()),
        ("é".as_bytes(), [0xC0, 0xAF].as_slice()),
        ("€".as_bytes(), [0xED, 0xA0, 0x80].as_slice()),
        ("😀".as_bytes(), [0xF0, 0x9F, 0x98, 0x41].as_slice()),
        ("😀".as_bytes(), [0xF4, 0x90, 0x80, 0x80].as_slice()),
    ] {
        let mut bent = payload.clone();
        let mut at = 0;
        // Both copies: the text and the run.
        while let Some(found) = bent
            .get(at..)
            .and_then(|rest| rest.windows(from.len()).position(|w| w == from))
        {
            let start = at + found;
            bent[start..start + from.len()].copy_from_slice(to);
            at = start + from.len();
        }
        assert_ne!(bent, payload);
        assert_eq!(
            read_payload(&bent),
            None,
            "{to:x?}: skipped, never half read"
        );
    }
}

#[test]
fn huge_bodies_are_cut_at_the_bound() {
    let huge = "é".repeat(FORM_MAX * 3);
    for wire in [
        messaging::Body {
            text: huge.clone(),
            rich: None,
        },
        messaging::Body {
            text: huge.clone(),
            rich: Some(RichText {
                blocks: vec![line(BlockKind::Quote, vec![words(&huge)])],
            }),
        },
    ] {
        let body = read(wire).expect("a message");
        assert_eq!(body.text(), huge);
        let form = body.form();
        assert!(form.is_cut());
        let Some(Block::Paragraph(spans)) = form.blocks().first() else {
            panic!("its text, as a paragraph: {form:?}");
        };
        assert_eq!(spans, &[text(&"é".repeat(FORM_MAX))]);
    }
}
