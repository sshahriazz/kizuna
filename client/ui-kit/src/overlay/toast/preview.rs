//! The Gallery page of toasts: buttons that push a neutral toast with an action, a success
//! and an error, into the window's corner; and a toast of each tone held still.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window, div,
};

use super::card::{Card, Say, card};
use super::{Toast, ToastTone, Toaster, toast};
use crate::ActiveTheme as _;
use crate::avatar::{Person, avatar};
use crate::button::preview::row;
use crate::button::{ButtonStyle, IconButtonSize, button, icon_button};
use crate::icon::Icon;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Sizable as _, Size};

/// What each tone's toast says, and its action.
const SAYS: [(ToastTone, &str, Option<&str>); 5] = [
    (ToastTone::Neutral, "Message deleted.", Some("Undo")),
    (ToastTone::Success, "Invite sent to 3 people.", Some("View")),
    (
        ToastTone::Warning,
        "You're offline. Messages will send when you reconnect.",
        None,
    ),
    (
        ToastTone::Danger,
        "Couldn't upload \"brief.pdf\". Check your connection and try again.",
        Some("Try again"),
    ),
    (
        ToastTone::Info,
        "A new version is ready. It installs when you quit.",
        None,
    ),
];

/// The toast that stands for someone's message (the in-app notification).
fn notice() -> Toast {
    toast(NOTICE_WORDS)
        .title(NOTICE_TITLE)
        .leading(|_, _| face())
        .other_action("Mark as read", |_, _| {})
        .action("Reply", |_, _| {})
        .on_open(|_, _| {})
}

const NOTICE_TITLE: &str = "Mei Chen in #design";
const NOTICE_WORDS: &str = "Can you check the new rail spacing before the review? I moved the \
    workspace icons up by 4 px so the unread dots line up with the channel names.";

/// The sender's picture.
fn face() -> AnyElement {
    avatar("toast-face", &Person::new("mei", "Mei Chen"))
        .decorative()
        .into_any_element()
}

/// [`notice`] held still.
fn still_notice(cx: &App) -> AnyElement {
    let theme = cx.theme();
    let small = |id: &'static str, label: &'static str, style| {
        button(id, label)
            .variant(style)
            .size(Size::Small)
            .into_any_element()
    };
    let close = icon_button("toast-still-notice-close", Icon::X, "Dismiss")
        .box_size(IconButtonSize::Tool)
        .into_any_element();
    let say = Say {
        title: Some(NOTICE_TITLE.into()),
        message: NOTICE_WORDS.into(),
        leading: Some(face()),
        open: None,
    };
    div()
        .w(theme.layout.toast_width)
        .child(card(
            Card {
                id: "toast-still-notice".into(),
                say,
                tone: ToastTone::Neutral,
                other: Some(small(
                    "toast-still-read",
                    "Mark as read",
                    ButtonStyle::Ghost,
                )),
                action: Some(small("toast-still-reply", "Reply", ButtonStyle::Soft)),
                close,
                live: false,
            },
            theme,
        ))
        .into_any_element()
}

/// The preview's state: the toaster and the buttons that push to it.
struct Host {
    toaster: Entity<Toaster>,
    root: FocusHandle,
    triggers: [FocusHandle; 4],
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        let toaster = cx.new(|cx| Toaster::new(&root, cx));
        Self {
            toaster,
            root,
            triggers: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        }
    }
}

/// The toast of `SAYS[which]`.
fn said(which: usize) -> Toast {
    let (tone, message, action) = SAYS[which];
    let made = toast(message).tone(tone);
    match action {
        Some(label) => made.action(label, |_, _| {}),
        None => made,
    }
}

/// A toast of `tone` held still: its buttons drawn, not live.
fn still(which: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (tone, message, action) = SAYS[which];
    let action = action.map(|label| {
        button(("toast-still-action", which), label)
            .variant(ButtonStyle::Soft)
            .size(Size::Small)
            .on_tone(tone != ToastTone::Neutral)
            .into_any_element()
    });
    let close = icon_button(("toast-still-close", which), Icon::X, "Dismiss")
        .box_size(IconButtonSize::Tool)
        .into_any_element();
    div()
        .w(theme.layout.toast_width)
        .child(card(
            Card {
                id: ("toast-still", which).into(),
                say: Say::message(message.into()),
                tone,
                other: None,
                action,
                close,
                live: false,
            },
            theme,
        ))
        .into_any_element()
}

impl Component for Toaster {
    const NAME: &'static str = "Toast";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Short notes about what just happened, stacked at the \
        window's bottom right, newest at the bottom: neutral or a status's colours, an \
        optional action and a ×. Each leaves after a while (not while hovered or focused; \
        errors stay), at most three at once; one standing for a message has a title, a picture and \
        two buttons, and screen readers hear each as it arrives.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("toast-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, toaster, triggers) = {
            let h = host.read(cx);
            (h.root.clone(), h.toaster.clone(), h.triggers.clone())
        };
        let pusher = |which: usize| {
            let toaster = toaster.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                toaster.update(cx, |t, cx| {
                    t.push(said(which), cx);
                });
            }
        };
        let live = [
            ("toast-push-neutral", "Delete a message", 0),
            ("toast-push-success", "Send an invite", 1),
            ("toast-push-error", "Upload a file", 3),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (id, label, which))| {
            button(id, label)
                .focusable(&triggers[i])
                .on_click(pusher(which))
                .into_any_element()
        })
        .collect::<Vec<_>>();
        let mut live = live;
        let noticed = toaster.clone();
        live.push(
            button("toast-push-notice", "Mention someone")
                .focusable(&triggers[3])
                .on_click(move |_, _, cx| {
                    noticed.update(cx, |t, cx| {
                        t.push(notice(), cx);
                    });
                })
                .into_any_element(),
        );
        let mut stills: Vec<AnyElement> = (0..SAYS.len()).map(|i| still(i, cx)).collect();
        stills.push(still_notice(cx));
        div()
            .track_focus(&root)
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: each pushes a toast into the window's corner",
                live,
                &theme,
            ))
            .child(row(
                "Held still: each tone, and someone's message",
                stills,
                &theme,
            ))
            .child(Toaster::layer(&toaster))
            .into_any_element()
    }
}
