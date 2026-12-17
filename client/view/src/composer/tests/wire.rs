//! The editor's text out as a formatted send, and a message back in.

use kizuna_client_core::backend::body::{Marks as FormMarks, Mention as FormMention, Span};
use kizuna_client_core::backend::{
    Body, ChannelId, Command, Formatted, FormattedLine, LineKind, MessagingCommand, PersonId,
};
use kizuna_client_engine::{Intent, MessagingIntent, Outcome};
use kizuna_rich_text::{Block, Fragment, Inline, Line, ListKind, Marks, Mention};

use super::super::wire::{self, Names};
use super::{Desk, NOW_MS, general, mei, mid, msg};
use crate::tests::{id, ws};

struct Known;

impl Names for Known {
    fn person(&self, id: PersonId) -> String {
        if id == mei() {
            "Mei Chen".into()
        } else {
            "Someone".into()
        }
    }

    fn channel(&self, id: ChannelId) -> Option<String> {
        (id == general()).then(|| "general".into())
    }
}

fn bold() -> Marks {
    Marks {
        bold: true,
        ..Marks::default()
    }
}

/// "Hi **there** @Mei Chen", a bullet, and two lines of code.
fn written() -> Fragment {
    let mut first = Line::new(Block::Paragraph);
    first.push_text("Hi ", &Marks::default());
    first.push_text("there", &bold());
    first.push_text(" ", &Marks::default());
    first.push_mention(Mention::user(mei().to_string(), "Mei Chen"));
    let mut item = Line::new(Block::List {
        kind: ListKind::Bullet,
        indent: 1,
    });
    item.push_text("a point", &Marks::default());
    let mut code = Line::new(Block::Code { lang: "rs".into() });
    code.push_text("let a = 1;", &Marks::default());
    let mut code2 = Line::new(Block::Code { lang: "rs".into() });
    code2.push_text("let b = 2;", &Marks::default());
    Fragment {
        lines: vec![first, item, code, code2],
    }
}

#[test]
fn the_editors_text_goes_line_by_line_with_its_marks_and_mentions() {
    let formatted = wire::formatted(&written());
    let kinds: Vec<&LineKind> = formatted.lines.iter().map(|l| &l.kind).collect();
    assert_eq!(
        kinds,
        [
            &LineKind::Paragraph,
            &LineKind::Bullet { indent: 1 },
            &LineKind::Code { lang: "rs".into() },
            &LineKind::Code { lang: "rs".into() },
        ]
    );
    let first = formatted.lines.first().map(|l| l.spans.clone());
    assert_eq!(
        first,
        Some(vec![
            Span::Text {
                text: "Hi ".into(),
                marks: FormMarks::default(),
            },
            Span::Text {
                text: "there".into(),
                marks: FormMarks {
                    bold: true,
                    ..FormMarks::default()
                },
            },
            Span::Text {
                text: " ".into(),
                marks: FormMarks::default(),
            },
            Span::Mention(FormMention::Person(mei())),
        ])
    );
    assert!(!formatted.is_plain());
    assert!(formatted.check().is_ok());
}

#[test]
fn a_chip_whose_id_isnt_one_goes_as_its_words() {
    let mut line = Line::new(Block::Paragraph);
    line.push_mention(Mention::user("not-an-id", "Pasted"));
    let formatted = wire::formatted(&Fragment { lines: vec![line] });
    assert_eq!(
        formatted.lines.first().map(|l| l.spans.clone()),
        Some(vec![Span::Text {
            text: "@Pasted".into(),
            marks: FormMarks::default(),
        }])
    );
}

#[test]
fn a_send_is_posted_at_once_with_its_reply_and_files() {
    let mut desk = Desk::new(vec![msg(1, mei(), "hello")]);
    let intent = wire::send(
        Some(ws()),
        general(),
        &written(),
        Vec::new(),
        Some(mid(1)),
        NOW_MS,
    );
    let Intent::Messaging(MessagingIntent::Send { options, .. }) = &intent else {
        panic!("a send: {intent:?}")
    };
    assert_eq!(options.reply_to, Some(mid(1)));
    let outcome = desk.handle(intent);
    assert!(matches!(outcome, Outcome::Posted(_)), "{outcome:?}");
    // Yours shows at once, sending (the list draws it from `outgoing`).
    assert_eq!(desk.engine.messages().outgoing(general()).count(), 1);
    let sent = desk
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })));
    let Some((_, Command::Messaging(MessagingCommand::SendMessage { options, .. }))) = sent else {
        panic!("the send went")
    };
    assert!(options.formatted.is_some());
    assert_eq!(options.reply_to, Some(mid(1)));
}

#[test]
fn an_empty_composer_sends_nothing() {
    let mut desk = Desk::new(vec![]);
    let empty = Fragment::from_plain("   ");
    let outcome = desk.handle(wire::send(
        Some(ws()),
        general(),
        &empty,
        Vec::new(),
        None,
        NOW_MS,
    ));
    assert!(matches!(outcome, Outcome::Refused(_)), "{outcome:?}");
}

#[test]
fn a_message_comes_back_as_the_editors_text() {
    let formatted = wire::formatted(&written());
    let body: Body = formatted.body();
    let back = wire::fragment(body.form(), &Known);
    // The same lines: what was written comes back to edit.
    assert_eq!(wire::formatted(&back), formatted.trimmed());
    let chip = back.lines.first().and_then(|l| l.inlines.last()).cloned();
    assert_eq!(
        chip,
        Some(Inline::Mention(Mention::user(
            mei().to_string(),
            "Mei Chen"
        )))
    );
}

#[test]
fn what_has_no_chip_yet_comes_back_as_words() {
    let lines = vec![FormattedLine::paragraph(vec![
        Span::Mention(FormMention::Here),
        Span::Text {
            text: " see ".into(),
            marks: FormMarks::default(),
        },
        Span::Mention(FormMention::Channel(general())),
        Span::Text {
            text: " and ".into(),
            marks: FormMarks::default(),
        },
        Span::Mention(FormMention::Channel(id("elsewhere"))),
    ])];
    let body = Formatted { lines }.body();
    let back = wire::fragment(body.form(), &Known);
    let text: Vec<String> = back.lines.iter().map(Line::plain_text).collect();
    assert_eq!(
        text,
        [format!(
            "@here see #general and <#{}>",
            id::<()>("elsewhere")
        )]
    );
}

#[test]
fn files_alone_come_back_as_an_empty_line() {
    let back = wire::fragment(Body::plain("").form(), &Known);
    assert_eq!(back.lines.len(), 1);
    assert!(back.is_empty());
}

#[test]
fn only_words_the_editor_keeps_can_be_edited() {
    let line = |span: Span| {
        Formatted {
            lines: vec![FormattedLine::paragraph(vec![span])],
        }
        .body()
    };
    let mentions = |mention| line(Span::Mention(mention));
    assert!(wire::editable(
        wire::formatted(&written()).body().form(),
        &Known
    ));
    assert!(wire::editable(
        mentions(FormMention::Channel(general())).form(),
        &Known
    ));
    for kept_out in [
        mentions(FormMention::Role(id("admins"))),
        mentions(FormMention::Here),
        mentions(FormMention::Everyone),
        mentions(FormMention::Channel(id("elsewhere"))),
    ] {
        assert!(!wire::editable(kept_out.form(), &Known), "{kept_out:?}");
    }
}
