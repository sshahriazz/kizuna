//! The Gallery pages of the message row and the typing indicator: every row kind the list
//! shows, in the sample's words (`docs/design/identity/src/chat.html`), each drawn from the
//! kit's message parts as a screen draws them.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
};

use super::{
    BodyBlock, Lead, Marks, MessageRow, RowTint, Run, SendNote, SystemPiece, SystemText,
    TypingLine, link_card, message_body, message_row, name_line, reactions_bar, reply_quote,
    send_note, system_line, thread_line, tombstone, typing_line,
};
use crate::ActiveTheme as _;
use crate::avatar::{AvatarSize, Person, avatar};
use crate::chip::{add_reaction_chip, reaction_chip};
use crate::icon::Icon;
use crate::layout::divider;
use crate::registry::{Component, Scope, Status};
use crate::traits::Toggleable as _;

/// Plain words.
fn words(text: &'static str) -> Run {
    Run {
        text: text.into(),
        marks: Marks::default(),
    }
}

/// Words that look like `marks`.
fn marked(text: &'static str, marks: Marks) -> Run {
    Run {
        text: text.into(),
        marks,
    }
}

/// An author's avatar for a row's lead.
fn face(id: &str, name: &'static str) -> Lead {
    let person = Person::new(id, name);
    Lead::Avatar(
        avatar("avatar", &person)
            .avatar_size(AvatarSize::Message)
            .decorative()
            .into_any_element(),
    )
}

/// A run's first row: `name` at `time`, then `body`.
fn first(
    id: &'static str,
    name: &'static str,
    time: &'static str,
    body: Vec<BodyBlock>,
) -> MessageRow {
    message_row(id, face(id, name))
        .child(
            name_line("name", name, time, format!("Today at {time}"))
                .profile_soon("Profiles are coming soon."),
        )
        .child(message_body("body", body))
}

/// Every row kind, top to bottom.
fn rows() -> Vec<AnyElement> {
    let nothing: super::OnPress = Rc::new(|_, _| {});
    let link = Marks {
        link: Some("https://kizuna.chat".into()),
        ..Marks::default()
    };
    let mention = Marks {
        mention: true,
        ..Marks::default()
    };
    let code = Marks {
        code: true,
        ..Marks::default()
    };
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let spoiler = Marks {
        spoiler: true,
        ..Marks::default()
    };
    vec![
        first(
            "aiko",
            "Aiko Tanaka",
            "17:42",
            vec![BodyBlock::line(&[
                words("Pushed the new rail spacing to the "),
                marked("gallery", link),
                words(". Groups "),
                marked("breathe", bold),
                words(" a lot more now."),
            ])],
        )
        .child(
            reactions_bar("reactions", "Reactions")
                .chip(
                    "thumbs up",
                    reaction_chip("thumbs", "👍", "thumbs up", 3).toggle_state(true),
                )
                .chip(
                    "party popper",
                    reaction_chip("party", "🎉", "party popper", 2),
                )
                .add(add_reaction_chip("add"), Some(Rc::new(|_, _, _| {}))),
        )
        .into_any_element(),
        message_row("aiko-2", Lead::Time("17:43".into()))
            .child(message_body(
                "body",
                vec![BodyBlock::line(&[words("Screenshots are in the thread.")])],
            ))
            .child(thread_line(
                "thread",
                vec![
                    Person::new("mateo", "Mateo Ruiz"),
                    Person::new("priya", "Priya Nair"),
                ],
                2,
                "3 replies",
                "Last reply 2 h ago",
                "3 replies, Last reply 2 h ago",
            ))
            .into_any_element(),
        divider().label("today", "Today").into_any_element(),
        divider()
            .label("new", "New messages")
            .strong()
            .into_any_element(),
        message_row("mateo", face("mateo", "Mateo Ruiz"))
            .tint(RowTint::Mention)
            .child(
                name_line("name", "Mateo Ruiz", "09:14", "Today at 09:14")
                    .profile_soon("Profiles are coming soon."),
            )
            .child(
                reply_quote(
                    "reply",
                    Person::new("aiko", "Aiko Tanaka"),
                    "Pushed the new rail spacing to the gallery…",
                    "Reply to Aiko Tanaka",
                )
                .on_press(nothing.clone()),
            )
            .child(message_body(
                "body",
                vec![BodyBlock::line(&[
                    words("Looks great. "),
                    marked("@Noa", mention),
                    words(" can we try "),
                    marked("8 px", code),
                    words(" between groups before Friday?"),
                ])],
            ))
            .into_any_element(),
        first(
            "lars",
            "Lars Eriksen",
            "09:26",
            vec![BodyBlock::Code {
                lang: "rust".into(),
                text: "let gap = space(Group); // 8 px\nrail.gap(gap).child(\"spaces\")".into(),
            }],
        )
        .child(
            link_card("card", "https://kizuna.chat/gallery", "kizuna.chat")
                .title(Some("Gallery".into()))
                .description(Some("Every kit component, in each identity.".into())),
        )
        .into_any_element(),
        message_row("noa", face("noa", "Noa Kim"))
            .child(
                name_line("name", "Noa Kim", "09:31", "Today at 09:31")
                    .sent(true)
                    .profile_soon("Profiles are coming soon."),
            )
            .child(message_body(
                "body",
                vec![BodyBlock::line(&[
                    words("On it. The winner: "),
                    marked("8 px", spoiler),
                    words("."),
                ])],
            ))
            .into_any_element(),
        message_row("noa-2", Lead::Time("09:32".into()))
            .child(
                message_body("body", vec![BodyBlock::line(&[words("👀")])])
                    .only_emoji(vec![SharedString::new_static("👀")]),
            )
            .into_any_element(),
        message_row("deleted", Lead::Time("09:33".into()))
            .child(tombstone(Icon::Trash, "Message deleted"))
            .into_any_element(),
        message_row("pending", Lead::Time("09:34".into()))
            .tint(RowTint::Pending)
            .child(message_body(
                "body",
                vec![BodyBlock::line(&[words("Shipping it.")])],
            ))
            .child(send_note("note", SendNote::Pending, "Sending…"))
            .into_any_element(),
        message_row("failed", Lead::Time("09:35".into()))
            .tint(RowTint::Failed)
            .child(message_body(
                "body",
                vec![BodyBlock::line(&[words("Shipping it.")])],
            ))
            .child(
                send_note("note", SendNote::Failed, "Couldn't send.")
                    .on_retry(nothing.clone())
                    .on_delete(nothing),
            )
            .into_any_element(),
        message_row("joined", Lead::Icon(Icon::UserPlus))
            .child(system_line(
                "line",
                SystemText::new(&[
                    SystemPiece::Name("Priya Nair".into()),
                    SystemPiece::Text(" joined #design.".into()),
                ]),
                Vec::new(),
                "09:40",
            ))
            .into_any_element(),
    ]
}

impl Component for MessageRow {
    const NAME: &'static str = "Message row";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A message in the list (docs/04 §9.6): the first of a run \
        with its avatar, name and time; continuations with their time on hover; replies, \
        mentions, reactions, threads, code, link cards, a spoiler (click or its Tab stop shows \
        it), jumbo emoji, tombstones, your pending and failed messages, system messages and the dividers between them.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        div()
            .max_w(theme.layout.reading_max)
            .flex()
            .flex_col()
            .children(rows())
            .into_any_element()
    }
}

impl Component for TypingLine {
    const NAME: &'static str = "Typing indicator";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The line under the message list saying who is typing \
        (docs/04 §9.6): looping dots and the names. Its height stays when nobody is typing, so \
        the list never moves.";

    fn preview(_: &mut Window, _: &mut App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .child(typing_line(
                "typing-two",
                vec![
                    ("Aiko".into(), true),
                    (" and ".into(), false),
                    ("Mateo".into(), true),
                    (" are typing…".into(), false),
                ],
            ))
            .child(typing_line("typing-none", Vec::new()))
            .into_any_element()
    }
}
