//! Formatted words (F-C31) as the app sends them: a send's and an edit's
//! body with its blocks (`messaging.send_message`, `edits.edit_message`)
//! comes back formatted, pushed and on a page; one breaking the
//! formatting rules is refused in the contract's words, nothing sent.

use kizuna_client_core::backend::body::{Marks, Mention, Span};
use kizuna_client_core::backend::{
    ChannelId, ChatMessage, ErrorCode, Formatted, FormattedLine, HistoryAnchor, LineKind,
    MessageId, MessagingCommand, MessagingReply, PersonId, Push, SendOptions,
};
use kizuna_contract_messaging::{self as messaging, edits, formatting};

use super::{general_of_a_team, say, subscribe};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "send_message_formatted",
        covers: &[messaging::SEND_MESSAGE],
        run: send_message_formatted,
    },
    Scenario {
        name: "edit_message_formatted",
        covers: &[edits::EDIT_MESSAGE],
        run: edit_message_formatted,
    },
];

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

/// Bold words with a link, a bulleted item naming `me`, a quote and a
/// line of code.
fn formatted(first: &str, me: PersonId) -> Formatted {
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
                    Span::Mention(Mention::Person(me)),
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

/// A link no reader should follow (the rules take http, https, mailto).
fn bad_link() -> Formatted {
    Formatted {
        lines: vec![FormattedLine::paragraph(vec![text(
            "click",
            link("javascript:alert(1)"),
        )])],
    }
}

fn send(channel: ChannelId, f: &Formatted) -> MessagingCommand {
    MessagingCommand::SendMessage {
        channel,
        text: f.text(),
        options: SendOptions {
            formatted: Some(f.clone()),
            ..SendOptions::default()
        },
    }
}

fn edit(channel: ChannelId, message: MessageId, f: &Formatted) -> MessagingCommand {
    MessagingCommand::EditMessage {
        channel,
        message,
        text: f.text(),
        formatted: Some(f.clone()),
    }
}

/// `message` as a page of `channel` reads it.
fn on_a_page(
    w: &mut dyn World,
    channel: ChannelId,
    message: MessageId,
) -> Result<Option<ChatMessage>, Failure> {
    let page = w.me().messaging(MessagingCommand::FetchHistory {
        channel,
        anchor: HistoryAnchor::Latest,
        limit: 10,
    })?;
    let page = want!(page, MessagingReply::History(h) => h);
    Ok(page.messages.into_iter().find(|m| m.id == message))
}

fn send_message_formatted(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    w.me().messaging(subscribe(vec![general]))?;
    let f = formatted("Ship", w.my_id());
    let sent = w.me().messaging(send(general, &f))?;
    let id = want!(sent, MessagingReply::MessageSent { id, .. } => id);
    let heard = w.me().expect_push("message_posted", |p| match p {
        Push::MessagePosted(m, _) if m.id == id => Some(m.clone()),
        _ => None,
    })?;
    let (words, body) = (f.text(), f.body());
    same!(
        (heard.text(), heard.body()),
        (Some(words.as_str()), Some(&body)),
        "pushed formatted, with the server's text"
    );
    let read = on_a_page(w, general, id)?;
    same!(
        read.as_ref().and_then(ChatMessage::body),
        Some(&body),
        "read back formatted"
    );

    w.me().refused(
        send(general, &bad_link()),
        ErrorCode::Invalid,
        formatting::BAD_LINK,
    )?;
    w.me().expect_quiet("message_posted for a bad link", |p| {
        matches!(p, Push::MessagePosted(..))
    })
}

fn edit_message_formatted(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    w.me().messaging(subscribe(vec![general]))?;
    let hi = say(w, general, "hi")?;
    w.me().expect_push("message_posted", |p| match p {
        Push::MessagePosted(m, _) if m.id == hi => Some(()),
        _ => None,
    })?;
    let f = formatted("Shipped", w.my_id());
    let edited = w.me().messaging(edit(general, hi, &f))?;
    want!(edited, MessagingReply::Edited { changed: true, .. } => ());
    let now = w.me().expect_push("message_edited", |p| match p {
        Push::MessageEdited(m) if m.id == hi => Some(m.clone()),
        _ => None,
    })?;
    let (words, body) = (f.text(), f.body());
    same!(
        (now.text(), now.body()),
        (Some(words.as_str()), Some(&body)),
        "edited formatted, with the server's text"
    );
    let read = on_a_page(w, general, hi)?;
    same!(
        read.as_ref().and_then(ChatMessage::body),
        Some(&body),
        "read back formatted"
    );

    w.me().refused(
        edit(general, hi, &bad_link()),
        ErrorCode::Invalid,
        formatting::BAD_LINK,
    )?;
    w.me().expect_quiet("message_edited for a bad link", |p| {
        matches!(p, Push::MessageEdited(_))
    })
}
