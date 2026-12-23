//! Formatted words (F-C31), scripted: a send or an edit is checked by the
//! formatting rules first (their words, nothing sent), goes with its
//! blocks and the server's text, shows formatted at once (your row) and
//! once answered; a plain one goes as plain words; Retry sends it again
//! the same.

use kizuna_client_core::backend::body::{Marks, Mention, Span};
use kizuna_client_core::backend::{
    ApiError, Body, ErrorCode, Formatted, FormattedLine, LineKind, MessagingCommand,
    MessagingReply, Push, Refusal, SendOptions, messages,
};
use kizuna_client_engine::{Intent, MessagingIntent, Outcome};

use super::{answer, messaging, opened, sent_one};
use crate::media::file;
use crate::support::*;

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

/// A blank line, bold words with a link, a bulleted item naming Mei, a
/// quote and a line of code.
fn formatted(first: &str) -> Formatted {
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    Formatted {
        lines: vec![
            FormattedLine::paragraph(Vec::new()),
            FormattedLine::paragraph(vec![
                text(first, bold),
                text(" see ", Marks::default()),
                text("the notes", link("https://kizuna.chat/notes")),
            ]),
            FormattedLine {
                kind: LineKind::Bullet { indent: 0 },
                spans: vec![
                    text("ask ", Marks::default()),
                    Span::Mention(Mention::Person(id("mei"))),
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

fn send(f: Formatted) -> Intent {
    messaging(MessagingIntent::Send {
        workspace: Some(id("team")),
        channel: ch("general"),
        text: "what the composer shows".into(),
        options: SendOptions {
            formatted: Some(f),
            ..SendOptions::default()
        },
        written_at_ms: 5,
    })
}

fn invalid(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.into()))
}

#[test]
fn a_formatted_send_goes_with_its_blocks_and_shows_formatted() {
    let (mut e, script) = opened();
    let general = ch("general");
    let bad = Formatted {
        lines: vec![FormattedLine::paragraph(vec![text(
            "click",
            link("javascript:alert(1)"),
        )])],
    };
    assert_eq!(e.handle(send(bad), at(2)), invalid(messages::BAD_LINK));
    assert!(script.take_sent().is_empty(), "nothing went");

    let f = formatted("Ship");
    let Outcome::Posted(local) = e.handle(send(f.clone()), at(2)) else {
        panic!("posted")
    };
    let (went_as, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Messaging(MessagingCommand::SendMessage {
            channel: general,
            text: f.text(),
            options: SendOptions {
                formatted: Some(f.trimmed()),
                ..SendOptions::default()
            },
        }),
        "the server's text, the blank line dropped"
    );
    let row = e.messages().outgoing_message(local).expect("your row");
    assert_eq!(row.body, f.body(), "shown formatted at once");

    // Failed, then Retry: the same command under the same id.
    e.poll(at(2));
    script.say(Event::Reply(
        went_as,
        Err(ApiError::new(ErrorCode::Forbidden, "down").into()),
    ));
    e.poll(at(3));
    script.take_sent();
    assert_eq!(
        e.handle(Intent::RetryMessage { local }, at(4)),
        Outcome::Done
    );
    assert_eq!(sent_one(&script), (went_as, command));
}

#[test]
fn a_plain_formatted_send_goes_as_plain_words() {
    let (mut e, script) = opened();
    let plain = Formatted {
        lines: vec![FormattedLine::paragraph(vec![
            text(" hi ", Marks::default()),
            Span::Mention(Mention::Here),
        ])],
    };
    let Outcome::Posted(local) = e.handle(send(plain), at(2)) else {
        panic!("posted")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::SendMessage {
            channel: ch("general"),
            text: "hi <!here>".into(),
            options: SendOptions::default(),
        })
    );
    let row = e.messages().outgoing_message(local).expect("your row");
    assert_eq!(row.body, Body::plain("hi <!here>"));
}

#[test]
fn a_formatted_edit_is_checked_sent_and_shown_when_answered() {
    let (mut e, script) = opened();
    let (general, m2) = (ch("general"), id("general-2"));
    let edit = |f: Formatted| {
        messaging(MessagingIntent::Edit {
            channel: general,
            message: m2,
            text: "what the composer shows".into(),
            formatted: Some(f),
        })
    };
    let deep = Formatted {
        lines: vec![FormattedLine {
            kind: LineKind::Numbered { indent: 3 },
            spans: vec![text("too deep", Marks::default())],
        }],
    };
    assert_eq!(e.handle(edit(deep), at(2)), invalid(messages::BAD_FORMAT));
    assert!(script.take_sent().is_empty(), "nothing went");

    let f = formatted("Shipped");
    let Outcome::Sent(edited) = e.handle(edit(f.clone()), at(2)) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::EditMessage {
            channel: general,
            message: m2,
            text: f.text(),
            formatted: Some(f.trimmed()),
        })
    );
    script.say(Event::Reply(
        edited,
        answer(MessagingReply::Edited {
            changed: true,
            seq: 4,
            edited_at_ms: 9,
        }),
    ));
    e.poll(at(3));
    let m = &e.messages().get(general)[1];
    assert_eq!((m.body(), m.edited_at_ms), (Some(&f.body()), Some(9)));
}

#[test]
fn an_edit_may_empty_the_words_only_of_a_message_with_files() {
    let (mut e, script) = opened();
    let mut with_files = message("general", 4, ada());
    with_files.attachments = vec![file("plan")];
    script.say(Event::Pushed(Push::MessagePosted(
        Box::new(with_files),
        None,
    )));
    e.poll(at(2));
    script.take_sent();
    let empty = |message: &str| {
        messaging(MessagingIntent::Edit {
            channel: ch("general"),
            message: id(message),
            text: String::new(),
            formatted: Some(Formatted { lines: Vec::new() }),
        })
    };
    let refused = e.handle(empty("general-3"), at(2));
    assert!(matches!(refused, Outcome::Refused(_)), "{refused:?}");
    assert!(script.take_sent().is_empty(), "nothing went");

    let sent = e.handle(empty("general-4"), at(2));
    assert!(matches!(sent, Outcome::Sent(_)), "{sent:?}");
    let Command::Messaging(MessagingCommand::EditMessage { text, .. }) = sent_one(&script).1 else {
        panic!("the edit")
    };
    assert_eq!(text, "");
}

#[test]
fn a_message_scheduled_keeps_its_formatting() {
    const NOW: i64 = 1_800_000_000_000;
    let (mut e, script) = opened();
    let schedule = |f: Formatted| {
        messaging(MessagingIntent::Schedule {
            channel: ch("general"),
            text: "what the composer shows".into(),
            formatted: Some(f),
            send_at_ms: NOW + 3_600_000,
            now_ms: NOW,
        })
    };
    let empty = e.handle(schedule(Formatted { lines: Vec::new() }), at(2));
    assert!(matches!(empty, Outcome::Refused(_)), "{empty:?}");
    assert!(script.take_sent().is_empty(), "nothing went");

    let f = formatted("Ship");
    e.handle(schedule(f.clone()), at(2));
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::ScheduleMessage {
            channel: ch("general"),
            text: f.text(),
            formatted: Some(f.trimmed()),
            send_at_ms: NOW + 3_600_000,
        })
    );
}
