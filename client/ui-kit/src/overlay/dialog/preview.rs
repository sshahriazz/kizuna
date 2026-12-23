//! The Gallery page of dialogs: an alert dialog asking one question, a dialog whose body
//! scrolls between its header and footer, and, held still, the alert dialog and a dialog saying
//! why its Save didn't go.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div,
};

use super::parts::{Parts, panel};
use super::{Dialog, DialogSize, Outcome, dialog_action};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::button::{ButtonStyle, button};
use crate::overlay::surface::max_height;
use crate::overlay::{Kind, Slot};
use crate::press::{Politeness, live};
use crate::registry::{Component, Scope, Status};
use crate::text::toned;
use crate::theme::Tone;
use crate::traits::Clickable as _;
use crate::{Theme, TypographyExt as _};

const LEAVE_TITLE: &str = "Leave Design Club?";
const LEAVE_BODY: &str = "You'll lose access to its channels and messages. An admin can \
    invite you back.";
const NOTICE: &str = "You're offline, so the topic isn't saved. Save again once you're back.";
const GUIDELINES: [&str; 6] = [
    "Be kind. Disagree with ideas, never with people.",
    "Keep threads on topic: start a new thread for a new question.",
    "Share work in progress early. Say what kind of feedback you want.",
    "Credit others' work when you post it, and link to where it came from.",
    "Use the channel's pinned messages for anything everyone should read.",
    "Ask an admin before inviting people from outside the workspace.",
];

/// The preview's state: the slot, the triggers and what the last dialog did.
struct Host {
    slot: Slot<Dialog>,
    root: FocusHandle,
    triggers: [FocusHandle; 2],
    last: SharedString,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        Self {
            slot: Slot::new(&root),
            root,
            triggers: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            last: "nothing yet".into(),
        }
    }

    fn open(&mut self, which: usize, window: &mut Window, cx: &mut Context<Self>) {
        let host = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |host: &mut Self| &mut host.slot,
            move |_, cx| {
                if which == 0 {
                    leave(&host, cx)
                } else {
                    guidelines(&host, cx)
                }
            },
            window,
            cx,
        );
    }
}

/// An action that notes `what` happened, and closes the dialog.
fn did(
    host: &WeakEntity<Host>,
    what: &'static str,
) -> impl Fn(&mut Window, &mut App) -> Outcome + 'static {
    let host = host.clone();
    move |_, cx| {
        host.update(cx, |h, cx| {
            h.last = what.into();
            cx.notify();
        })
        .ok();
        Outcome::Close
    }
}

fn text(content: &'static str) -> AnyElement {
    div().child(content).into_any_element()
}

/// The alert dialog: one question, the safe choice first, the destructive one named by its
/// verb.
fn leave(host: &WeakEntity<Host>, cx: &mut Context<Dialog>) -> Dialog {
    Dialog::new(LEAVE_TITLE, cx)
        .alert()
        .body(|_, _| text(LEAVE_BODY))
        .actions(
            [
                dialog_action("dialog-leave-cancel", "Cancel").safe(),
                dialog_action("dialog-leave-confirm", "Leave workspace")
                    .variant(ButtonStyle::Danger)
                    .on_press(did(host, "left the workspace")),
            ],
            cx,
        )
}

/// A dialog whose body is taller than its room: it scrolls between the header and footer.
fn guidelines(host: &WeakEntity<Host>, cx: &mut Context<Dialog>) -> Dialog {
    Dialog::new("Channel guidelines", cx)
        .size(DialogSize::Medium)
        .body(|_, cx| {
            div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s3)
                .children(GUIDELINES.into_iter().map(text))
                .into_any_element()
        })
        .actions(
            [
                dialog_action("dialog-guidelines-later", "Not now").safe(),
                dialog_action("dialog-guidelines-accept", "Accept")
                    .variant(ButtonStyle::Primary)
                    .on_press(did(host, "accepted the guidelines")),
            ],
            cx,
        )
}

/// The alert dialog held still: its buttons drawn, not live.
fn still(max_height: Pixels, theme: &Theme) -> AnyElement {
    let buttons = vec![
        button("dialog-still-cancel", "Cancel").into_any_element(),
        button("dialog-still-confirm", "Leave workspace")
            .variant(ButtonStyle::Danger)
            .into_any_element(),
    ];
    let parts = Parts {
        title: LEAVE_TITLE.into(),
        close: None,
        pinned: None,
        body: Some(text(LEAVE_BODY)),
        notice: None,
        buttons,
        width: DialogSize::Small.width(theme),
        max_height,
        scroll: None,
        scrolls: false,
    };
    div()
        .id("dialog-still")
        .role(Role::Group)
        .aria_label("An alert dialog, held still")
        .child(panel(parts, theme))
        .into_any_element()
}

/// A dialog whose Save didn't go, held still: it says why over its buttons.
fn still_notice(max_height: Pixels, theme: &Theme) -> AnyElement {
    let buttons = vec![
        button("dialog-notice-cancel", "Cancel").into_any_element(),
        button("dialog-notice-save", "Save")
            .variant(ButtonStyle::Primary)
            .into_any_element(),
    ];
    let notice = div()
        .id("dialog-notice")
        .role(Role::Alert)
        .aria_label(NOTICE)
        .child(toned(Tone::Danger, NOTICE));
    let parts = Parts {
        title: "Channel topic".into(),
        close: None,
        pinned: None,
        body: Some(text("Plans, questions and progress on the new site.")),
        notice: Some(live(notice, Politeness::Assertive).into_any_element()),
        buttons,
        width: DialogSize::Small.width(theme),
        max_height,
        scroll: None,
        scrolls: false,
    };
    div()
        .id("dialog-still-notice")
        .role(Role::Group)
        .aria_label("A dialog saying why its Save didn't go, held still")
        .child(panel(parts, theme))
        .into_any_element()
}

impl Component for Dialog {
    const NAME: &'static str = "Dialog";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A modal panel over the scrim: a title and ×, a body \
        that scrolls between rules when it overflows, a notice that stays in sight when an \
        action didn't go, and its actions right-aligned with the \
        primary last. An alert dialog asks one question: no ×, the scrim doesn't close it, and \
        focus starts on the safe choice. A busy action keeps it open until it finishes.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("dialog-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, triggers, last) = {
            let h = host.read(cx);
            (h.root.clone(), h.triggers.clone(), h.last.clone())
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let opener = |which: usize| {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| h.open(which, window, cx));
            }
        };
        let live = [
            button("dialog-open-leave", "Leave workspace…")
                .focusable(&triggers[0])
                .on_click(opener(0))
                .into_any_element(),
            button("dialog-open-guidelines", "Channel guidelines")
                .focusable(&triggers[1])
                .on_click(opener(1))
                .into_any_element(),
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(format!("Last: {last}"))
                .into_any_element(),
        ];
        div()
            .track_focus(&root)
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: an alert dialog, and a dialog whose body scrolls",
                live,
                &theme,
            ))
            .child(row(
                "Held still: an alert dialog, and a dialog saying why its Save didn't go",
                [
                    still(max_height(window, &theme), &theme),
                    still_notice(max_height(window, &theme), &theme),
                ],
                &theme,
            ))
            .children(overlay)
            .into_any_element()
    }
}
