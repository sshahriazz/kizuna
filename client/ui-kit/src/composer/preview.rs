//! The composer's Gallery page: every state of the frame, in the sample's words
//! (`docs/design/identity/src/chat.html`, docs/04 §9.3): empty, replying, editing, with files
//! on their way, in and failed, slow mode, offline, and the read-only strip.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    div,
};

use super::drop::{Dropping, still_card};
use super::{
    Composer, ComposerTools, ContextKind, StatusKind, composer, composer_status, composer_tools,
    context_bar, read_only_strip, save_button, upload_tile,
};
use crate::ActiveTheme as _;
use crate::TypographyExt as _;
use crate::button::{IconButton, icon_button};
use crate::icon::Icon;
use crate::layout::ReadingColumn as _;
use crate::registry::{Component, Scope, Status};
use crate::text_editor::TextEditor;
use crate::traits::Disableable as _;

/// A frameless rich field kept across frames, holding `text`, named `key`.
fn field(
    key: &'static str,
    text: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextEditor> {
    window.use_keyed_state(key, cx, move |_, cx| {
        let mut field = TextEditor::rich("Message #design", cx)
            .frameless()
            .submit_on_enter(true)
            .placeholder("Message #design");
        if !text.is_empty() {
            field.update_editor(cx, |editor| editor.insert_text(text));
        }
        field
    })
}

/// The tool row: Add, a divider, Mention, Emoji, Attach, then `status` and `send`.
fn tools(id: &'static str, send: impl IntoElement) -> ComposerTools {
    let tool = |name: &str, glyph: Icon, label: &'static str| -> IconButton {
        icon_button(SharedString::from(format!("{id}-{name}")), glyph, label)
    };
    composer_tools(id)
        .leading(tool("add", Icon::Plus, "Add"))
        .tool(tool("mention", Icon::At, "Mention"))
        .tool(tool("emoji", Icon::Smile, "Emoji"))
        .tool(tool("attach", Icon::Paperclip, "Attach"))
        .send(send)
}

/// The send icon button, `disabled` while there is nothing to send.
fn send(id: &'static str, disabled: bool) -> IconButton {
    IconButton::send(id, "Send").disabled(disabled)
}

/// A composer `id` around the field `key` holding `text`.
fn frame(
    id: &'static str,
    key: &'static str,
    text: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Composer {
    let field = field(key, text, window, cx);
    let focus = field.read(cx).focus_handle().clone();
    composer(id, &focus).field(field)
}

/// Every state, top to bottom, each under its caption.
fn states(window: &mut Window, cx: &mut App) -> Vec<(&'static str, AnyElement)> {
    let empty = frame("composer-empty", "composer-empty-field", "", window, cx).tools(tools(
        "composer-empty-tools",
        send("composer-empty-send", true),
    ));
    let reply = frame(
        "composer-reply",
        "composer-reply-field",
        "Looks great, ship it",
        window,
        cx,
    )
    .context(
        context_bar(
            "composer-reply-bar",
            ContextKind::Reply {
                lead: "Replying to ".into(),
                name: "Aiko Tanaka".into(),
            },
            "Cancel reply",
        )
        .a11y_label("Replying to Aiko Tanaka"),
    )
    .tools(tools(
        "composer-reply-tools",
        send("composer-reply-send", false),
    ));
    let edit = frame(
        "composer-edit",
        "composer-edit-field",
        "Pushed the new rail spacing",
        window,
        cx,
    )
    .context(context_bar(
        "composer-edit-bar",
        ContextKind::Edit {
            text: "Editing message".into(),
        },
        "Cancel editing",
    ))
    .tools(tools(
        "composer-edit-tools",
        save_button("composer-edit-save", "Save"),
    ));
    let files = frame("composer-files", "composer-files-field", "", window, cx)
        .tray([
            upload_tile("composer-tile-going", "design.fig", "1.2 of 4.8 MB")
                .uploading(0.25, "Uploading design.fig")
                .on_remove("Remove design.fig", |_, _, _| {})
                .a11y_label("design.fig, 1.2 of 4.8 MB"),
            upload_tile("composer-tile-in", "brief.pdf", "PDF · 2.4 MB")
                .on_remove("Remove brief.pdf", |_, _, _| {}),
            upload_tile(
                "composer-tile-failed",
                "rail-spacing.png",
                "Couldn't upload.",
            )
            .image(true)
            .failed("Try again", |_, _, _| {})
            .on_remove("Remove rail-spacing.png", |_, _, _| {}),
        ])
        .tools(tools(
            "composer-files-tools",
            send("composer-files-send", true),
        ));
    let slow = frame(
        "composer-slow",
        "composer-slow-field",
        "One more thing",
        window,
        cx,
    )
    .tools(
        tools("composer-slow-tools", send("composer-slow-send", true))
            .status(composer_status(StatusKind::Slow, "12 s")),
    );
    let offline = frame("composer-offline", "composer-offline-field", "", window, cx).tools(
        tools(
            "composer-offline-tools",
            send("composer-offline-send", true),
        )
        .status(composer_status(
            StatusKind::Offline,
            "Will send when you're back online",
        )),
    );
    vec![
        ("Empty", empty.into_any_element()),
        ("Replying", reply.into_any_element()),
        ("Editing", edit.into_any_element()),
        (
            "Files on their way, in and failed",
            files.into_any_element(),
        ),
        ("Slow mode", slow.into_any_element()),
        ("Offline", offline.into_any_element()),
        (
            "Read-only",
            read_only_strip("composer-read-only", "You can read #deploys but not post.")
                .into_any_element(),
        ),
        (
            "Files dragged over the pane",
            still_card(
                &Dropping::Takes("Drop to attach to #design".into()),
                cx.theme().size.avatar_96,
                cx,
            ),
        ),
        (
            "Files dragged where you may not post",
            still_card(
                &Dropping::Refuses("You can read #deploys but not post.".into()),
                cx.theme().size.avatar_96,
                cx,
            ),
        ),
    ]
}

impl Component for Composer {
    const NAME: &'static str = "Composer";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Where a message is written (docs/04 §9.3): the raised \
        frame around the rich editor, with the reply or edit bar, the attachment tray's upload \
        tiles, the tool row with its status text and send, the read-only strip in its \
        place when you may only read, and the card over the pane while files are dragged \
        over it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        // Each in the reading column, as a message pane sets it (its sides meet the plates').
        let rows = states(window, cx).into_iter().map(|(caption, state)| {
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s1_5)
                .reading_column(&theme)
                .child(
                    div()
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.text_muted)
                        .child(caption),
                )
                .child(state)
        });
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w_full()
            .max_w(theme.layout.reading_max)
            .children(rows.collect::<Vec<_>>())
            .into_any_element()
    }
}
