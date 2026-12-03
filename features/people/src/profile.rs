//! Full profile (§6.3 "People", the right panel): everything about someone.
//! Picture, name, pronouns, title, presence and status; "Message" (yours:
//! "Set a status"); then their username, local time, time zone, role and
//! the channels you share.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{layout, space};
use kizuna_ui_kit::{ActiveTheme, Theme, TypographyExt, a11y, typography};

use crate::card::{ProfileEvent, role_chip, status_line};
use crate::{local_time, presence_name, presence_of};

pub struct FullProfile {
    person: &'static mock::Person,
    close: FocusHandle,
    primary: FocusHandle,
}

impl EventEmitter<ProfileEvent> for FullProfile {}

impl Focusable for FullProfile {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.primary.clone()
    }
}

impl FullProfile {
    pub fn new(person: &str, cx: &mut Context<Self>) -> Self {
        Self {
            person: mock::person_by_id(person),
            close: cx.focus_handle().tab_stop(true),
            primary: cx.focus_handle().tab_stop(true),
        }
    }

    #[must_use]
    pub fn person(&self) -> &'static str {
        self.person.id
    }

    /// The channels you both are in.
    #[must_use]
    pub fn shared_channels(&self) -> Vec<&'static mock::Channel> {
        let id = self.person.id;
        mock::channels()
            .filter(|ch| {
                let members = mock::channel_members(ch.id);
                members.iter().any(|p| p.id == id) && members.iter().any(|p| p.id == mock::ME)
            })
            .collect()
    }
}

fn fact(
    id: &'static str,
    term: &'static str,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> gpui::Div {
    let value: SharedString = value.into();
    div()
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .child(
            div()
                .type_style(&typography::CAPTION)
                .text_color(theme.colors.text_muted)
                .child(term),
        )
        .child(
            div()
                .type_style(&typography::BODY)
                .child(a11y::text(id, format!("{term}: {value}")).into_any_element()),
        )
}

impl Render for FullProfile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let p = self.person;
        let id = p.id;
        let mine = id == mock::ME;
        let presence = presence_of(p, cx);
        let (time, compared) = local_time(p);
        let shared: Vec<_> = self
            .shared_channels()
            .into_iter()
            .map(|ch| {
                div()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(format!("# {}", ch.name))
            })
            .collect();
        let primary = if mine {
            button(
                "profile-status",
                "Set a status",
                ButtonStyle::Primary,
                &self.primary,
                &theme,
            )
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::EditStatus)))
        } else {
            button(
                "profile-message",
                "Message",
                ButtonStyle::Primary,
                &self.primary,
                &theme,
            )
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ProfileEvent::Message(id))))
        };
        let me_too = if mine { "you" } else { p.name };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(layout::HEADER))
                    .px(px(space::S4))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("profile-heading")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label("Profile")
                            .type_style(&typography::TITLE_3)
                            .child("Profile"),
                    )
                    .child(
                        icon_button(
                            "close-profile",
                            Icon::X,
                            "Close profile",
                            &self.close,
                            &theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::Close))),
                    ),
            )
            .child(
                div()
                    .id("profile-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        screen::frame("people.profile", "details", cx)
                            .h_auto()
                            .child(
                                div()
                                    .p(px(space::S4))
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S4))
                                    .child(
                                        avatar(
                                            SharedString::from(format!("profile-avatar-{id}")),
                                            p.id,
                                            p.name,
                                            96.0,
                                        )
                                        .presence(presence)
                                        .on_surface(c.bg_raised)
                                        .decorative(),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::S1))
                                            .child(
                                                div()
                                                    .id("profile-name")
                                                    .role(Role::Heading)
                                                    .aria_level(3)
                                                    .aria_label(p.name)
                                                    .type_style(&typography::TITLE_2)
                                                    .child(p.name),
                                            )
                                            .child(
                                                div()
                                                    .type_style(&typography::BODY)
                                                    .text_color(c.text_secondary)
                                                    .child(a11y::text(
                                                        "profile-about",
                                                        format!("{} · {}", p.title, p.pronouns),
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(space::S1_5))
                                                    .child(
                                                        div()
                                                            .type_style(&typography::SMALL)
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .child(a11y::text(
                                                                "profile-presence",
                                                                presence_name(presence),
                                                            )),
                                                    )
                                                    .child(role_chip(p.role, &theme)),
                                            ),
                                    )
                                    .children(status_line("profile-status-text", p, &theme, cx))
                                    .child(div().flex().child(primary))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::S3))
                                            .child(fact(
                                                "profile-username",
                                                "Username",
                                                format!("@{}", p.username),
                                                &theme,
                                            ))
                                            .child(fact(
                                                "profile-time",
                                                "Local time",
                                                format!("{time}, {compared}"),
                                                &theme,
                                            ))
                                            .child(fact(
                                                "profile-zone",
                                                "Time zone",
                                                p.timezone,
                                                &theme,
                                            ))
                                            .child(fact("profile-role", "Role", p.role, &theme)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::S1))
                                            .child(
                                                div()
                                                    .id("profile-shared")
                                                    .role(Role::Heading)
                                                    .aria_level(3)
                                                    .aria_label("Channels in common")
                                                    .type_style(&typography::CAPTION)
                                                    .text_color(c.text_muted)
                                                    .child(if mine {
                                                        "Your channels".to_owned()
                                                    } else {
                                                        format!("Channels with {me_too} and you")
                                                    }),
                                            )
                                            .children(shared),
                                    ),
                            ),
                    ),
            )
    }
}
