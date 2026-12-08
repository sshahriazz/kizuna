//! Settings → Profile: how others see you. Display name, username (fixed),
//! pronouns, title, time zone and picture; **Save** keeps the changes
//! ("Saved" shows until the next edit).
//!
//! Keys: Change picture, the fields in order, the time zone (a menu), Save.
//! Enter in a field saves too.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::avatar::{avatar, hue_index};
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::menu::{self, ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, form, heading, screen, status};

use crate::common::{self, stop};
use crate::mock;

/// The longest display name, in characters.
pub const NAME_MAX: usize = 64;

pub struct ProfileSettings {
    name: Entity<TextEditor>,
    pronouns: Entity<TextEditor>,
    title: Entity<TextEditor>,
    username: &'static str,
    time_zone: usize,
    zone_picker: Select,
    menu: Slot<ContextMenu>,
    /// Index into [`mock::PICTURE_COLOURS`].
    picture: usize,
    change_picture: FocusHandle,
    save: FocusHandle,
    saved: bool,
    _subscriptions: Vec<Subscription>,
}

/// An avatar seed whose colour is picture `ix` (the avatar picks its
/// colour from the id).
fn seed(ix: usize) -> SharedString {
    (0..)
        .map(|n| {
            if n == 0 {
                core::ME.to_owned()
            } else {
                format!("{}-{n}", core::ME)
            }
        })
        .find(|s| hue_index(s) == ix % mock::PICTURE_COLOURS.len())
        .unwrap_or_default()
        .into()
}

impl ProfileSettings {
    /// Your profile, filled in.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let me = core::person_by_id(core::ME);
        let field = |label: &'static str, value: &'static str, cx: &mut Context<Self>| {
            let f = cx.new(|cx| TextEditor::single_line(label, cx));
            f.update(cx, |f, cx| f.update_editor(cx, |e| e.insert_text(value)));
            f
        };
        let name = field("Display name", me.name, cx);
        let pronouns = field("Pronouns", me.pronouns, cx);
        let title = field("Title", me.title, cx);
        let subscriptions = [&name, &pronouns, &title]
            .into_iter()
            .map(|f| {
                cx.subscribe_in(f, window, |v, _, e: &TextEditorEvent, window, cx| match e {
                    TextEditorEvent::Changed => {
                        v.saved = false;
                        cx.notify();
                    }
                    TextEditorEvent::Submit => v.save(window, cx),
                })
            })
            .collect();
        Self {
            name,
            pronouns,
            title,
            username: me.username,
            time_zone: mock::TIME_ZONES
                .iter()
                .position(|z| *z == me.timezone)
                .unwrap_or(0),
            zone_picker: Select::new(cx),
            menu: Slot::default(),
            picture: hue_index(core::ME),
            change_picture: stop(cx),
            save: stop(cx),
            saved: false,
            _subscriptions: subscriptions,
        }
    }

    #[must_use]
    pub fn display_name(&self, cx: &App) -> String {
        self.name.read(cx).editor().plain_text().trim().to_owned()
    }

    #[must_use]
    pub fn time_zone(&self) -> &'static str {
        mock::TIME_ZONES[self.time_zone]
    }

    /// The picture's colour ("teal").
    #[must_use]
    pub fn picture(&self) -> &'static str {
        mock::PICTURE_COLOURS[self.picture]
    }

    #[must_use]
    pub fn saved(&self) -> bool {
        self.saved
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Saves (in this mock: shows "Saved"), unless the name is empty.
    pub fn save(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let name = self.display_name(cx);
        let error = if name.is_empty() {
            Some("Add a display name: it's what people see.".into())
        } else if name.chars().count() > NAME_MAX {
            Some(format!("Keep it to {NAME_MAX} characters.").into())
        } else {
            None
        };
        let ok = error.is_none();
        self.name.update(cx, |f, cx| f.set_error(error, cx));
        self.saved = ok;
        cx.notify();
    }

    fn next_picture(&mut self, cx: &mut Context<Self>) {
        self.picture = (self.picture + 1) % mock::PICTURE_COLOURS.len();
        self.saved = false;
        cx.notify();
    }

    fn open_zones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.time_zone;
        let items = mock::TIME_ZONES
            .iter()
            .enumerate()
            .map(|(i, z)| MenuItem::new(i.to_string(), *z).checked(i == current))
            .collect();
        let at = self.zone_picker.at.get();
        menu::open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Time zone",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    v.time_zone = i.min(mock::TIME_ZONES.len() - 1);
                    v.saved = false;
                }
            },
        );
    }
}

impl Render for ProfileSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let name = self.display_name(cx);
        let picture = div()
            .flex()
            .items_center()
            .gap(px(space::S4))
            .child(
                avatar(
                    "profile-picture",
                    seed(self.picture),
                    if name.is_empty() {
                        "?".to_owned()
                    } else {
                        name
                    },
                    64.0,
                )
                .on_surface(c.bg_app),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(
                        button(
                            "change-picture",
                            "Change picture",
                            ButtonStyle::Secondary,
                            &self.change_picture,
                            &theme,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.next_picture(cx))),
                    )
                    .child(form::hint(
                        "picture-now",
                        format!("Your initials on {}", self.picture()),
                        &theme,
                    )),
            );
        // Read-only: it can't be changed.
        let username = form::copy_field(
            "profile-username",
            format!("@{}", self.username),
            false,
            &theme,
        )
        .role(Role::Group)
        .aria_label(format!("Username: {}", self.username));
        let zone = self.zone_picker.render(
            "time-zone",
            "Time zone",
            self.time_zone(),
            self.menu.is_open(),
            &theme,
            cx.listener(|v, _, w, cx| v.open_zones(w, cx)),
        );
        let save = div()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .child(
                button(
                    "profile-save",
                    "Save",
                    ButtonStyle::Primary,
                    &self.save,
                    &theme,
                )
                .on_click(cx.listener(|v, _, w, cx| v.save(w, cx))),
            )
            .when(self.saved, |d| {
                d.child(
                    status::live_line("profile-saved", "Saved", Tone::Good, &theme)
                        .debug_selector(|| "profile-saved".into()),
                )
            });
        screen::frame("settings.profile", "your profile", cx)
            .h_auto()
            .child(
                common::body()
                    .child(
                        heading::section(
                            "profile-picture-group",
                            "Picture",
                            Some("Shown next to your messages and in the member list.".into()),
                            &theme,
                        )
                        .child(picture),
                    )
                    .child(
                        heading::section("profile-about", "About you", None, &theme)
                            .child(form::field("Display name", self.name.clone(), &theme))
                            .child(
                                form::field("Username", username, &theme).child(form::hint(
                                    "username-hint",
                                    "Your username can't be changed: it's how people mention you and how you sign in.",
                                    &theme,
                                )),
                            )
                            .child(form::field("Pronouns", self.pronouns.clone(), &theme))
                            .child(form::field("Title", self.title.clone(), &theme))
                            .child(form::field("Time zone", zone, &theme).child(form::hint(
                                "zone-hint",
                                "People see your local time on your profile.",
                                &theme,
                            ))),
                    )
                    .child(save),
            )
            .children(self.menu.render())
    }
}
