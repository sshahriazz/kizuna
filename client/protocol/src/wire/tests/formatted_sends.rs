//! Formatted words going out (F-C31): a send's and an edit's formatted
//! body goes as the wire body's blocks beside its plain text; plain words
//! go with no blocks. What the server reads back is the same body.

use kizuna_client_core::backend::body::{Marks, Mention, Span};
use kizuna_client_core::backend::{
    Formatted, FormattedLine, LineKind, MessagingCommand, PersonId, SendOptions,
};
use kizuna_contract_messaging::inline::Node;
use kizuna_contract_messaging::{self as messaging, BlockKind, MentionKind, edits, formatting};

use super::message_changes::{ADA, GENERAL, MESSAGE, cmd};
use super::*;

fn text(text: &str, marks: Marks) -> Span {
    Span::Text {
        text: text.into(),
        marks,
    }
}

/// "**ship** it" with a link, a bulleted item mentioning Ada, a quote and
/// a line of code.
fn formatted() -> Formatted {
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let link = Marks {
        link: Some("https://kizuna.chat".into()),
        ..Marks::default()
    };
    Formatted {
        lines: vec![
            FormattedLine::paragraph(vec![
                text("ship", bold),
                text(" it ", Marks::default()),
                text("here", link),
            ]),
            FormattedLine {
                kind: LineKind::Bullet { indent: 1 },
                spans: vec![
                    text("ask ", Marks::default()),
                    Span::Mention(Mention::Person(id(&ADA))),
                ],
            },
            FormattedLine {
                kind: LineKind::Quote,
                spans: vec![text("done is done", Marks::default())],
            },
            FormattedLine {
                kind: LineKind::Code {
                    lang: "rust".into(),
                },
                spans: vec![text("let x = 1;", Marks::default())],
            },
        ],
    }
}

/// The blocks `formatted()` goes as.
fn blocks(body: Option<messaging::Body>) -> Vec<messaging::Block> {
    body.and_then(|b| b.rich).expect("formatted").blocks
}

#[test]
fn a_formatted_send_goes_as_blocks_with_its_text() {
    let f = formatted();
    let send = cmd(MessagingCommand::SendMessage {
        channel: id(&GENERAL),
        text: f.text(),
        options: SendOptions {
            formatted: Some(f.clone()),
            ..SendOptions::default()
        },
    });
    let asked: messaging::SendMessage = sent(&send, messaging::SEND_MESSAGE);
    let body = asked.body.expect("a body");
    let ada: PersonId = id(&ADA);
    assert_eq!(
        body.text,
        format!("ship it here\nask <@{ada}>\ndone is done\nlet x = 1;")
    );
    // The server keeps it as sent: its own check writes the same text.
    let checked = formatting::checked(Some(&body), false).expect("passes the server's rules");
    assert_eq!(checked, body);

    let blocks = blocks(Some(body));
    let kinds: Vec<_> = blocks.iter().map(messaging::Block::kind).collect();
    assert_eq!(
        kinds,
        [
            BlockKind::Paragraph,
            BlockKind::Bullet,
            BlockKind::Quote,
            BlockKind::Code
        ]
    );
    let [para, item, _, code] = &blocks[..] else {
        panic!("four blocks")
    };
    assert_eq!((item.indent, code.lang.as_str()), (1, "rust"));
    let Some(Node::Run(ship)) = &para.inlines[0].node else {
        panic!("a run")
    };
    assert!(ship.bold && ship.link.is_empty());
    let Some(Node::Run(here)) = &para.inlines[2].node else {
        panic!("a run")
    };
    assert_eq!(here.link, "https://kizuna.chat");
    let Some(Node::Mention(m)) = &item.inlines[1].node else {
        panic!("a mention")
    };
    assert_eq!((m.kind(), m.id.as_slice()), (MentionKind::User, &ADA[..]));
}

#[test]
fn a_formatted_edit_goes_as_blocks_and_plain_words_without() {
    let f = formatted();
    let edit = cmd(MessagingCommand::EditMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        text: f.text(),
        formatted: Some(f.clone()),
    });
    let asked: messaging::EditMessage = sent(&edit, edits::EDIT_MESSAGE);
    assert_eq!(asked.body.as_ref().map(|b| b.text.clone()), Some(f.text()));
    assert_eq!(blocks(asked.body).len(), 4);

    let plain = cmd(MessagingCommand::EditMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        text: "hello".into(),
        formatted: None,
    });
    let asked: messaging::EditMessage = sent(&plain, edits::EDIT_MESSAGE);
    assert_eq!(
        asked.body,
        Some(messaging::Body {
            text: "hello".into(),
            rich: None
        })
    );
    let send = cmd(MessagingCommand::SendMessage {
        channel: id(&GENERAL),
        text: "hello".into(),
        options: SendOptions::default(),
    });
    let asked: messaging::SendMessage = sent(&send, messaging::SEND_MESSAGE);
    assert_eq!(
        asked.body.and_then(|b| b.rich),
        None,
        "plain words, no blocks"
    );
}
