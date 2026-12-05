//! Profile popover (§6.3 "People"): who someone is at a glance, next to
//! their name. Picture and presence, name, pronouns, title, status, local
//! time and role; "Message" (yours: "Set a status") and "View full
//! profile". The shell puts it in a popover.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::ActiveTheme;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, a11y, badge, heading, text, typography};

use crate::{local_time, presence_name, presence_of, status_of};

/// What the card (or the full profile) asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileEvent {
    /// Open (or start) the DM with them.
    Message(&'static str),
    /// Show their full profile.
    FullProfile(&'static str),
    /// Open your status editor.
    EditStatus,
    /// Close the full profile.
    Close,
}

pub struct ProfileCard {
    person: &'static mock::Person,
    primary: FocusHandle,
    full: FocusHandle,
}

impl EventEmitter<ProfileEvent> for ProfileCard {}

impl Focusable for ProfileCard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.primary.clone()
    }
}

impl ProfileCard {
    pub fn new(person: &str, cx: &mut Context<Self>) -> Self {
        Self {
            person: mock::person_by_id(person),
            primary: cx.focus_handle().tab_stop(true),
            full: cx.focus_handle().tab_stop(true),
        }
    }

    #[must_use]
    pub fn person(&self) -> &'static str {
        self.person.id
    }
}

/// The status line: "🌴 Away until Monday · until Monday".
pub(crate) fn status_line(
    id: &'static str,
    person: &mock::Person,
    theme: &Theme,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let (emoji, text, until) = status_of(person, cx)?;
    let words = match until {
        Some(u) => format!("{emoji} {text}, {u}"),
        None => format!("{emoji} {text}"),
    };
    Some(kizuna_ui_kit::card::well(theme).child(a11y::text(id, words)))
}

impl Render for ProfileCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let p = self.person;
        let mine = p.id == mock::ME;
        let presence = presence_of(p, cx);
        let (time, compared) = local_time(p);
        let id = p.id;
        let handle = format!("@{} · {}", p.username, p.pronouns);
        let when = format!("{time} local time, {compared}");
        let primary = if mine {
            button(
                "card-status",
                "Set a status",
                ButtonStyle::Primary,
                &self.primary,
                &theme,
            )
            .compact()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::EditStatus)))
        } else {
            button(
                "card-message",
                "Message",
                ButtonStyle::Primary,
                &self.primary,
                &theme,
            )
            .compact()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ProfileEvent::Message(id))))
        };
        let card = div()
            .id("profile-card")
            .role(Role::Group)
            .aria_label(format!("{}, profile", p.name))
            .w(px(300.0))
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        avatar(
                            SharedString::from(format!("card-avatar-{id}")),
                            p.id,
                            p.name,
                            64.0,
                        )
                        .presence(presence)
                        .on_surface(c.bg_overlay)
                        .decorative(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::S0_5))
                            .child(heading::title(
                                "card-name",
                                p.name,
                                2,
                                &typography::TITLE_3,
                                &theme,
                            ))
                            .child(text::readable(
                                "card-handle",
                                handle,
                                text::secondary,
                                &theme,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S1_5))
                                    .child(text::readable(
                                        "card-presence",
                                        presence_name(presence),
                                        text::secondary,
                                        &theme,
                                    ))
                                    .child(badge::label(p.role, &theme))
                                    .when(p.is_owner(), |d| d.child(badge::label("Owner", &theme))),
                            ),
                    ),
            )
            .children(status_line("card-status-text", p, &theme, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .child(text::readable(
                        "card-title",
                        p.title,
                        text::secondary,
                        &theme,
                    ))
                    .child(text::readable("card-time", when, text::secondary, &theme)),
            )
            .child(
                div().flex().gap(px(space::S2)).child(primary).child(
                    button(
                        "card-full",
                        "View full profile",
                        ButtonStyle::Secondary,
                        &self.full,
                        &theme,
                    )
                    .compact()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(ProfileEvent::FullProfile(id));
                    })),
                ),
            );
        screen::frame("people.profile-card", "this profile", cx)
            .w(px(300.0))
            .h_auto()
            .min_h(px(160.0))
            .denied("You can't see this person's profile. A workspace admin can give you access.")
            .child(card)
    }
}
