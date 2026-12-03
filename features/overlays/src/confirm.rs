//! Confirmations (§6.3 "Overlays"): the standard questions before leaving,
//! signing out, deleting or revoking, as kit dialogs. Each names the action
//! on its button and repeats the consequence; Cancel has focus when it
//! opens, and destructive ones are alert dialogs (a click outside doesn't
//! close them) with the action in `danger`.
//!
//! Keys: Cancel has focus; Tab to the action, Enter or Space to choose; Esc
//! cancels.

use gpui::{
    App, AppContext as _, Context, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, Shape};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TypographyExt, typography};

use crate::mock::INVITE_LINK;

/// The id of Cancel in every confirmation.
pub const CANCEL: &str = "cancel";

/// A standard confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// Leave a channel (by id).
    LeaveChannel(&'static str),
    /// Leave a workspace (by id).
    LeaveWorkspace(&'static str),
    SignOut,
    /// Delete a channel (by id).
    DeleteChannel(&'static str),
    /// Revoke the workspace's invite link.
    RevokeInvite,
}

impl Confirm {
    /// The [`DialogAction`] id that means "yes".
    #[must_use]
    pub fn action_id(self) -> &'static str {
        match self {
            Self::LeaveChannel(_) => "leave-channel",
            Self::LeaveWorkspace(_) => "leave-workspace",
            Self::SignOut => "sign-out",
            Self::DeleteChannel(_) => "delete-channel",
            Self::RevokeInvite => "revoke-invite",
        }
    }

    /// The action's button: "Leave channel".
    #[must_use]
    pub fn action_label(self) -> &'static str {
        match self {
            Self::LeaveChannel(_) => "Leave channel",
            Self::LeaveWorkspace(_) => "Leave workspace",
            Self::SignOut => "Sign out",
            Self::DeleteChannel(_) => "Delete channel",
            Self::RevokeInvite => "Revoke invite",
        }
    }

    /// Whether it can't be undone easily (an alert, the action in `danger`).
    #[must_use]
    pub fn destructive(self) -> bool {
        match self {
            Self::LeaveChannel(id) => channel(id).is_some_and(|c| c.private),
            Self::SignOut => false,
            Self::LeaveWorkspace(_) | Self::DeleteChannel(_) | Self::RevokeInvite => true,
        }
    }

    /// The question: "Leave #design?".
    #[must_use]
    pub fn title(self) -> String {
        match self {
            Self::LeaveChannel(id) => format!("Leave #{}?", channel_name(id)),
            Self::LeaveWorkspace(id) => format!("Leave {}?", workspace_name(id)),
            Self::SignOut => "Sign out?".to_owned(),
            Self::DeleteChannel(id) => format!("Delete #{}?", channel_name(id)),
            Self::RevokeInvite => "Revoke the invite link?".to_owned(),
        }
    }

    /// What happens.
    #[must_use]
    pub fn consequence(self) -> String {
        match self {
            Self::LeaveChannel(id) => {
                if channel(id).is_some_and(|c| c.private) {
                    "You'll stop getting its messages. It's private, so you'll need someone to add you again to come back.".to_owned()
                } else {
                    "You'll stop getting its messages and notifications. You can join again from the channel list.".to_owned()
                }
            }
            Self::LeaveWorkspace(id) => format!(
                "You'll lose access to every channel and DM in {}. To come back you'll need a new invite.",
                workspace_name(id)
            ),
            Self::SignOut => {
                "You'll need your server address and password to sign in again. Drafts on this computer are kept.".to_owned()
            }
            Self::DeleteChannel(id) => format!(
                "Every message and file in #{} is deleted for everyone. This can't be undone.",
                channel_name(id)
            ),
            Self::RevokeInvite => {
                "The link stops working at once. People who already joined stay.".to_owned()
            }
        }
    }
}

fn channel(id: &str) -> Option<&'static core::Channel> {
    core::channels().find(|c| c.id == id)
}

fn channel_name(id: &str) -> String {
    channel(id).map_or_else(|| id.to_owned(), |c| c.name.to_owned())
}

fn workspace_name(id: &str) -> String {
    core::WORKSPACES
        .iter()
        .find(|w| w.id == id)
        .map_or_else(|| id.to_owned(), |w| w.name.to_owned())
}

/// The dialog asking `kind`: Cancel (focused first) and the action. Listen
/// for `DialogEvent::Action(id)`: [`Confirm::action_id`] means yes.
pub fn confirm_dialog(kind: Confirm, _window: &mut Window, cx: &mut App) -> Dialog {
    let content = cx.new(|_| ConfirmView { kind });
    let action = DialogAction::new(
        kind.action_id(),
        kind.action_label(),
        if kind.destructive() {
            ButtonStyle::Danger
        } else {
            ButtonStyle::Primary
        },
    );
    let dialog = Dialog::new(kind.title(), Shape::Centre, cx)
        .body(kind.consequence())
        .content(content)
        .action(
            DialogAction::new(CANCEL, "Cancel", ButtonStyle::Secondary).initial(),
            cx,
        )
        .action(action, cx);
    if kind.destructive() {
        dialog.alert()
    } else {
        dialog
    }
}

/// What the question is about: the channel, workspace, account or link.
pub struct ConfirmView {
    kind: Confirm,
}

impl ConfirmView {
    #[must_use]
    pub fn kind(&self) -> Confirm {
        self.kind
    }
}

impl Render for ConfirmView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let square = |ic: Icon| {
            div()
                .flex_none()
                .size(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::MD))
                .bg(c.bg_hover)
                .child(icon::icon(ic, c.text_secondary))
                .into_any_element()
        };
        let (leading, title, detail): (gpui::AnyElement, SharedString, SharedString) =
            match self.kind {
                Confirm::LeaveChannel(id) | Confirm::DeleteChannel(id) => {
                    let ch = channel(id);
                    let private = ch.is_some_and(|c| c.private);
                    (
                        square(if private { Icon::Lock } else { Icon::Hash }),
                        format!("#{}", channel_name(id)).into(),
                        ch.map_or_else(String::new, |c| {
                            format!(
                                "{} members{}",
                                c.members,
                                if private { " · private" } else { "" }
                            )
                        })
                        .into(),
                    )
                }
                Confirm::LeaveWorkspace(id) => {
                    let ws = core::WORKSPACES.iter().find(|w| w.id == id);
                    (
                        div()
                            .flex_none()
                            .size(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::LG))
                            .bg(c.accent_subtle)
                            .type_style(&typography::SMALL)
                            .text_color(c.accent_text)
                            .child(ws.map_or("?", |w| w.initials))
                            .into_any_element(),
                        workspace_name(id).into(),
                        "Workspace".into(),
                    )
                }
                Confirm::SignOut => {
                    let me = core::person_by_id(core::ME);
                    (
                        avatar("confirm-avatar", me.id, me.name, 32.0)
                            .decorative()
                            .into_any_element(),
                        me.name.into(),
                        format!("@{} · chat.example.org", me.username).into(),
                    )
                }
                Confirm::RevokeInvite => (
                    square(Icon::ExternalLink),
                    "Invite link".into(),
                    INVITE_LINK.into(),
                ),
            };
        let summary = format!("{title}, {detail}");
        screen::frame("overlays.confirm", "the details", cx)
            .h_auto()
            .child(
                div()
                    .id("confirm-subject")
                    .debug_selector(|| "confirm-subject".into())
                    .role(Role::Group)
                    .aria_label(summary)
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .p(px(space::S3))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(c.border_subtle)
                    .bg(c.bg_sunken)
                    .child(leading)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::BODY_STRONG)
                                    .text_color(c.text_primary)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_secondary)
                                    .child(detail),
                            ),
                    ),
            )
    }
}
