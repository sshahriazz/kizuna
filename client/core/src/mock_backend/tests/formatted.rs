//! Formatted words (F-C31), as the server takes them: checked by the
//! formatting rules, kept formatted (pushed and read back so), a plain
//! one kept as plain text, a bad one refused with nothing sent.

use kizuna_contract_messaging::formatting;

use super::sending::{Run, send, sent, subscribe};
use super::*;
use crate::backend::body::{Marks, Mention, Span};
use crate::backend::{
    ChatMessage, Formatted, FormattedLine, HistoryAnchor, LineKind, MessageId, Push, SendOptions,
};
use crate::mock::ME_ID;

fn text(text: &str, marks: Marks) -> Span {
    Span::Text {
        text: text.into(),
        marks,
    }
}

fn link(to: &str) -> Marks {
    Marks {
        link: Some(to.into()),
        ..Marks::default()
    }
}

/// Bold words with a link, a bulleted item naming the mock person, a
/// quote and a line of code.
fn formatted(first: &str) -> Formatted {
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    Formatted {
        lines: vec![
            FormattedLine::paragraph(vec![
                text(first, bold),
                text(" see ", Marks::default()),
                text("the notes", link("https://kizuna.chat/notes")),
            ]),
            FormattedLine {
                kind: LineKind::Bullet { indent: 0 },
                spans: vec![
                    text("ask ", Marks::default()),
                    Span::Mention(Mention::Person(ME_ID)),
                ],
            },
            FormattedLine {
                kind: LineKind::Quote,
                spans: vec![text("done is done", Marks::default())],
            },
            FormattedLine {
                kind: LineKind::Code {
                    lang: String::new(),
                },
                spans: vec![text("cargo xtask check", Marks::default())],
            },
        ],
    }
}

fn send_formatted(channel: ChannelId, f: &Formatted) -> MessagingCommand {
    let options = SendOptions {
        formatted: Some(f.clone()),
        ..SendOptions::default()
    };
    send(channel, &f.text(), options)
}

fn edit_formatted(channel: ChannelId, message: MessageId, f: &Formatted) -> MessagingCommand {
    MessagingCommand::EditMessage {
        channel,
        message,
        text: f.text(),
        formatted: Some(f.clone()),
    }
}

/// `channel`'s newest page.
fn latest(r: &mut Run, channel: ChannelId) -> Vec<ChatMessage> {
    match r.ok(MessagingCommand::FetchHistory {
        channel,
        anchor: HistoryAnchor::Latest,
        limit: 50,
    }) {
        MessagingReply::History(page) => page.messages,
        other => panic!("history, got {other:?}"),
    }
}

/// The opened #general of a new team, subscribed to.
fn general(r: &mut Run) -> ChannelId {
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    general
}

#[test]
fn a_formatted_send_and_edit_are_kept_formatted() {
    let mut r = Run::new();
    let general = general(&mut r);
    let first = formatted("Ship");
    let (got, pushes) = r.go(send_formatted(general, &first));
    let Ok(Reply::Messaging(reply)) = got else {
        panic!("sent, got {got:?}")
    };
    let (id, _, _) = sent(reply);
    let [Push::MessagePosted(posted, _), Push::ChannelHeadAdvanced(_)] = pushes.as_slice() else {
        panic!("one push, got {pushes:?}")
    };
    assert_eq!(posted.body(), Some(&first.body()), "pushed formatted");
    assert_eq!(posted.text(), Some(first.text().as_str()));
    assert!(first.text().contains(&format!("<@{ME_ID}>")), "a token");

    let now = formatted("Shipped");
    let (_, pushes) = r.go(edit_formatted(general, id, &now));
    let [Push::MessageEdited(edited)] = pushes.as_slice() else {
        panic!("one push, got {pushes:?}")
    };
    assert_eq!(edited.body(), Some(&now.body()), "edited formatted");
    assert!(matches!(
        r.ok(edit_formatted(general, id, &now)),
        MessagingReply::Edited { changed: false, .. }
    ));
    let page = latest(&mut r, general);
    let read = page.iter().find(|m| m.id == id).expect("on the page");
    assert_eq!(read.body(), Some(&now.body()), "read back formatted");
    assert!(
        read.body().is_some_and(|b| b.form().blocks().len() > 1),
        "not one plain paragraph"
    );
}

#[test]
fn plain_formatting_is_kept_as_plain_text() {
    let mut r = Run::new();
    let general = general(&mut r);
    let plain = Formatted {
        lines: vec![
            FormattedLine::paragraph(Vec::new()),
            FormattedLine::paragraph(vec![text(" hi ", Marks::default())]),
        ],
    };
    let (_, pushes) = r.go(send_formatted(general, &plain));
    let [Push::MessagePosted(posted, _), Push::ChannelHeadAdvanced(_)] = pushes.as_slice() else {
        panic!("one push, got {pushes:?}")
    };
    assert_eq!(posted.body(), Some(&crate::backend::Body::plain("hi")));
}

#[test]
fn a_formatted_body_breaking_the_rules_is_refused_and_nothing_sent() {
    let mut r = Run::new();
    let general = general(&mut r);
    let before = latest(&mut r, general).len();
    let bad = Formatted {
        lines: vec![FormattedLine::paragraph(vec![text(
            "click",
            link("javascript:alert(1)"),
        )])],
    };
    let (got, pushes) = r.go(send_formatted(general, &bad));
    assert_eq!(got, refused(ErrorCode::Invalid, formatting::BAD_LINK));
    assert!(pushes.is_empty(), "nothing sent");
    assert_eq!(latest(&mut r, general).len(), before);

    let (id, _, _) = sent(r.ok(say(general, "hi")));
    let deep = Formatted {
        lines: vec![FormattedLine {
            kind: LineKind::Bullet { indent: 3 },
            spans: vec![text("too deep", Marks::default())],
        }],
    };
    let (got, pushes) = r.go(edit_formatted(general, id, &deep));
    assert_eq!(got, refused(ErrorCode::Invalid, formatting::BAD_FORMAT));
    assert!(pushes.is_empty(), "nothing changed");
}
