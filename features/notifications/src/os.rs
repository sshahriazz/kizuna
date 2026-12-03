//! OS notification (§6.3 "Notifications"): what a desktop notification from
//! Kizuna looks like. The app's name, the sender's picture, a title, two
//! lines of the message, "Reply" and "Mark as read", and a close button.
//! The shell draws it at the window's top-right, over everything but not
//! modal, and gives it focus.
//!
//! This is an in-window stand-in: posting real notifications to the OS
//! (Notification Center, the Windows action centre, libnotify) comes in a
//! later slice; this shows what they will say and do.
//!
//! **Keys.** Reply has focus first; Tab goes round Close, Mark as read and
//! Reply. Esc closes it.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, Dismiss, TypographyExt, typography};

use crate::inbox::{InboxItem, InboxKind, InboxTarget};

/// Width of the banner.
const WIDTH: f32 = 360.0;

/// What a notification says, and where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// "Mei Chen in #design".
    pub title: SharedString,
    pub body: SharedString,
    /// Who it is from (a mock person's id).
    pub from: &'static str,
    pub target: InboxTarget,
}

impl From<&InboxItem> for Notice {
    fn from(item: &InboxItem) -> Self {
        let who = mock::person_by_id(item.from).name;
        let title = match item.target {
            InboxTarget::Dm(_) => who.to_owned(),
            target => format!("{who} in {}", target.place()),
        };
        let body = match item.kind {
            InboxKind::Reaction(emoji) => format!("Reacted {emoji} to “{}”", item.text),
            _ => item.text.to_owned(),
        };
        Self {
            title: title.into(),
            body: body.into(),
            from: item.from,
            target: item.target,
        }
    }
}

/// A notification to preview: Mei mentions you in #design.
#[must_use]
pub fn sample() -> Notice {
    Notice {
        title: "Mei Chen in #design".into(),
        body: "@ada can you check the new rail spacing before the review? I moved the \
               workspace icons up by 4 px so the unread dots line up with the channel names."
            .into(),
        from: "mei",
        target: InboxTarget::Channel {
            channel: "design",
            message: Some(214),
        },
    }
}

/// What the notification asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationEvent {
    /// Show where it happened (Reply, or a click on it).
    Open(InboxTarget),
    /// Mark it read (and close it).
    MarkRead,
    /// Close it (the close button, or Esc).
    Dismiss,
}

pub struct OsNotification {
    notice: Notice,
    reply: FocusHandle,
    mark_read: FocusHandle,
    close: FocusHandle,
}

impl EventEmitter<NotificationEvent> for OsNotification {}

impl Focusable for OsNotification {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.reply.clone()
    }
}

impl OsNotification {
    pub fn new(notice: Notice, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            notice,
            reply: stop(cx),
            mark_read: stop(cx),
            close: stop(cx),
        }
    }

    #[must_use]
    pub fn notice(&self) -> &Notice {
        &self.notice
    }
}

impl Render for OsNotification {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let n = self.notice.clone();
        let who = mock::person_by_id(n.from);
        let target = n.target;
        div()
            .id("os-notification")
            .key_context("OsNotification")
            .role(Role::Dialog)
            .aria_label(format!("Notification from Kizuna: {}", n.title))
            .aria_description(n.body.clone())
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| {
                cx.emit(NotificationEvent::Dismiss);
            }))
            .w(px(WIDTH))
            .max_w_full()
            .rounded(px(radius::XL))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_overlay)
            .shadow(theme.shadow(Elevation::Overlay))
            .overflow_hidden()
            .child(
                screen::frame("notifications.os", "the notification", cx)
                    .h_auto()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S2))
                            .p(px(space::S3))
                            // Where it comes from.
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S1_5))
                                    .child(
                                        div()
                                            .flex_none()
                                            .size(px(16.0))
                                            .rounded(px(radius::SM))
                                            .bg(c.accent_solid)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .type_style(&typography::MICRO)
                                            .text_color(c.text_on_accent)
                                            .child("K"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .type_style(&typography::CAPTION)
                                            .text_color(c.text_secondary)
                                            .child("Kizuna"),
                                    )
                                    .child(
                                        div()
                                            .type_style(&typography::CAPTION)
                                            .text_color(c.text_muted)
                                            .child("now"),
                                    )
                                    .child(
                                        icon_button(
                                            "os-notification-close",
                                            Icon::X,
                                            "Close notification",
                                            &self.close,
                                            &theme,
                                        )
                                        .compact()
                                        .on_click(
                                            cx.listener(|_, _, _, cx| {
                                                cx.emit(NotificationEvent::Dismiss);
                                            }),
                                        ),
                                    ),
                            )
                            // Who, and what they said.
                            .child(
                                div()
                                    .id("os-notification-body")
                                    .flex()
                                    .items_start()
                                    .gap(px(space::S3))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, e: &gpui::ClickEvent, _, cx| {
                                        if let gpui::ClickEvent::Mouse(_) = e {
                                            cx.emit(NotificationEvent::Open(target));
                                        }
                                    }))
                                    .child(
                                        avatar("os-notification-avatar", who.id, who.name, 36.0)
                                            .decorative(),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::S0_5))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .type_style(&typography::BODY_STRONG)
                                                    .text_color(c.text_primary)
                                                    .child(n.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .line_clamp(2)
                                                    .type_style(&typography::SMALL)
                                                    .text_color(c.text_secondary)
                                                    .child(n.body.clone()),
                                            ),
                                    ),
                            )
                            // What to do.
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap(px(space::S2))
                                    .child(
                                        button(
                                            "os-notification-mark-read",
                                            "Mark as read",
                                            ButtonStyle::Ghost,
                                            &self.mark_read,
                                            &theme,
                                        )
                                        .compact()
                                        .on_click(
                                            cx.listener(|_, _, _, cx| {
                                                cx.emit(NotificationEvent::MarkRead);
                                            }),
                                        ),
                                    )
                                    .child(
                                        button(
                                            "os-notification-reply",
                                            "Reply",
                                            ButtonStyle::Secondary,
                                            &self.reply,
                                            &theme,
                                        )
                                        .compact()
                                        .on_click(
                                            cx.listener(move |_, _, _, cx| {
                                                cx.emit(NotificationEvent::Open(target));
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
    }
}
