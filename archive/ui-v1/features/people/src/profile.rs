//! Full profile (§6.3 "People", the right panel): everything about someone.
//! Picture, name, pronouns, title, presence and status; "Message" (yours:
//! "Set a status"); then their username, local time, time zone, role and
//! the channels you share.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, Theme, typography};
use kizuna_ui_kit::{badge, heading, screen, text};

use crate::card::{ProfileEvent, status_line};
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
        .child(text::caption(term, theme))
        // Seen: the value under its caption; heard: "Username: @mei.chen".
        .child(text::spoken(
            text::strong(value.clone(), theme),
            id,
            format!("{term}: {value}"),
        ))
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
            .enumerate()
            .map(|(i, ch)| {
                let name = format!("# {}", ch.name);
                list_item(("profile-shared-channel", i), Role::ListItem, name.clone())
                    .density(Density::Nav)
                    .child(name)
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
        let about = format!("{} · {}", p.title, p.pronouns);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("profile-heading", "Profile", 2, &theme).child(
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
                                            .child(heading::title(
                                                "profile-name",
                                                p.name,
                                                3,
                                                &typography::TITLE_2,
                                                &theme,
                                            ))
                                            .child(text::readable(
                                                "profile-about",
                                                about,
                                                text::secondary,
                                                &theme,
                                            ))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(space::S1_5))
                                                    .child(text::readable(
                                                        "profile-presence",
                                                        presence_name(presence),
                                                        text::secondary,
                                                        &theme,
                                                    ))
                                                    .child(badge::label(p.role, &theme))
                                                    .when(p.is_owner(), |d| {
                                                        d.child(badge::label("Owner", &theme))
                                                    }),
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
                                                heading::group_label(
                                                    "profile-shared",
                                                    if mine {
                                                        "Your channels".to_owned()
                                                    } else {
                                                        format!("Channels with {me_too} and you")
                                                    },
                                                    3,
                                                    &theme,
                                                )
                                                .aria_label("Channels in common"),
                                            )
                                            .child(
                                                div()
                                                    .id("profile-shared-list")
                                                    .role(Role::List)
                                                    .aria_label("Channels in common")
                                                    .flex()
                                                    .flex_col()
                                                    .children(shared),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}
