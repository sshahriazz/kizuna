//! Overview (§6.3 "Settings: workspace"): the workspace's name,
//! description and icon (its initials on a colour; "Change" picks the
//! colour), a few numbers about it, and the channel new members land in.
//! Save keeps the changes (and logs them).
//!
//! Keys: name, description, "Change", the default channel (a select), Save.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString, Styled, Window, div,
    prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::initials;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, TypographyExt, form, typography};

use crate::model::{Admin, Swatch, thousands};
use crate::ui::{self, Picker};

/// Messages sent this week (mock).
const MESSAGES_THIS_WEEK: usize = 18_406;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Saved {
    name: String,
    description: String,
    colour: Swatch,
    channel: &'static str,
}

pub struct Overview {
    admin: Entity<Admin>,
    name: Entity<TextEditor>,
    description: Entity<TextEditor>,
    colour: Swatch,
    channel: &'static str,
    saved: Saved,
    /// "Changes saved." after Save, until the next change.
    just_saved: bool,
    change: Picker,
    default_channel: Picker,
    save: FocusHandle,
    menu: Slot<ContextMenu>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for Overview {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.read(cx).focus_handle().clone()
    }
}

impl Overview {
    pub fn new(admin: Entity<Admin>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = Saved {
            name: admin.read(cx).name.to_string(),
            description: "Where the Kizuna team builds Kizuna.".into(),
            colour: Swatch::Indigo,
            channel: "general",
        };
        let name = cx.new(|cx| TextEditor::single_line("Workspace name", cx));
        let text = saved.name.clone();
        name.update(cx, |f, cx| f.update_editor(cx, |e| e.insert_text(&text)));
        let description = cx.new(|cx| {
            TextEditor::multi_line("Description", cx).placeholder("What is this workspace for?")
        });
        let text = saved.description.clone();
        description.update(cx, |f, cx| f.update_editor(cx, |e| e.insert_text(&text)));
        let changed = |view: &mut Self,
                       _: &Entity<TextEditor>,
                       e: &TextEditorEvent,
                       _: &mut Window,
                       cx: &mut Context<Self>| {
            if matches!(e, TextEditorEvent::Changed) {
                view.just_saved = false;
                cx.notify();
            }
        };
        let subs = vec![
            cx.subscribe_in(&name, window, changed),
            cx.subscribe_in(&description, window, changed),
        ];
        Self {
            admin,
            name,
            description,
            colour: saved.colour,
            channel: saved.channel,
            saved,
            just_saved: false,
            change: Picker::new(cx),
            default_channel: Picker::new(cx),
            save: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: subs,
        }
    }

    fn draft(&self, cx: &App) -> Saved {
        Saved {
            name: self.name.read(cx).editor().plain_text().trim().to_owned(),
            description: self
                .description
                .read(cx)
                .editor()
                .plain_text()
                .trim()
                .to_owned(),
            colour: self.colour,
            channel: self.channel,
        }
    }

    /// Whether there's something to save.
    #[must_use]
    pub fn dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.saved
    }

    #[must_use]
    pub fn default_channel(&self) -> &'static str {
        self.channel
    }

    #[must_use]
    pub fn colour(&self) -> Swatch {
        self.colour
    }

    /// Keeps the changes (a name can't be empty).
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        if draft.name.is_empty() {
            self.name.update(cx, |f, cx| {
                f.set_error(Some("Give the workspace a name.".into()), cx)
            });
            return;
        }
        self.name.update(cx, |f, cx| f.set_error(None, cx));
        let before = self.saved.clone();
        let mut changes = Vec::new();
        if before.name != draft.name {
            changes.push(("Name", before.name.clone(), draft.name.clone()));
        }
        if before.description != draft.description {
            changes.push((
                "Description",
                before.description.clone(),
                draft.description.clone(),
            ));
        }
        if before.colour != draft.colour {
            changes.push((
                "Icon colour",
                before.colour.label().to_owned(),
                draft.colour.label().to_owned(),
            ));
        }
        if before.channel != draft.channel {
            changes.push((
                "Default channel",
                format!("#{}", before.channel),
                format!("#{}", draft.channel),
            ));
        }
        let name: SharedString = draft.name.clone().into();
        self.admin.update(cx, |a, cx| {
            a.name = name.clone();
            if !changes.is_empty() {
                a.record("Updated workspace", &name, changes);
            }
            cx.notify();
        });
        self.saved = draft;
        self.just_saved = true;
        cx.notify();
    }

    fn open_colours(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = Swatch::ALL
            .iter()
            .map(|s| MenuItem::new(s.label(), s.label()).checked(*s == self.colour))
            .collect();
        let at = self.change.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Icon colour",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Some(s) = Swatch::ALL.iter().find(|s| s.label() == id) {
                    v.colour = *s;
                    v.just_saved = false;
                }
            },
        );
    }

    fn open_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::channels()
            .map(|c| MenuItem::new(c.id, format!("#{}", c.name)).checked(c.id == self.channel))
            .collect();
        let at = self.default_channel.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Default channel",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Some(c) = mock::channels().find(|c| c.id == id) {
                    v.channel = c.id;
                    v.just_saved = false;
                }
            },
        );
    }
}

impl Render for Overview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let draft_name = self.name.read(cx).editor().plain_text();
        let letters = initials(draft_name.trim(), 2);
        let general = mock::channel_by_id("general").members as usize;
        let stats = [
            ("Members", thousands(general)),
            ("Channels", mock::channels().count().to_string()),
            ("Messages this week", thousands(MESSAGES_THIS_WEEK)),
        ];
        let stats = div()
            .flex()
            .gap(px(space::S3))
            .children(stats.iter().enumerate().map(|(i, (label, value))| {
                ui::card(&theme)
                    .id(("stat", i))
                    .role(Role::Group)
                    .aria_label(format!("{label}: {value}"))
                    .flex_1()
                    .p(px(space::S4))
                    .gap(px(space::S1))
                    .child(ui::muted(*label, &theme))
                    .child(
                        div()
                            .type_style(&typography::TITLE_2)
                            .text_color(c.text_primary)
                            .child(value.clone()),
                    )
            }));
        let icon = div()
            .flex()
            .items_center()
            .gap(px(space::S4))
            .child(
                div()
                    .id("workspace-icon")
                    .role(Role::Image)
                    .aria_label(format!(
                        "Workspace icon: {letters} on {}",
                        self.colour.label()
                    ))
                    .size(px(64.0))
                    .rounded(px(radius::XL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(self.colour.color(&theme))
                    .text_color(c.text_on_avatar)
                    .text_size(px(24.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(letters),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(self.change.render(
                        "change-icon",
                        "Icon colour",
                        "Change",
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_colours(w, cx)),
                    ))
                    .child(ui::muted("Its initials on a colour.", &theme)),
            );
        let channel = format!("#{}", self.channel);
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "overview",
                "Overview",
                "How the workspace looks to everyone in it.",
                &theme,
            ))
            .child(stats)
            .child(form::field("Name", self.name.clone(), &theme))
            .child(form::field("Description", self.description.clone(), &theme))
            .child(form::field("Icon", icon, &theme))
            .child(form::field(
                "Default channel",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(space::S1))
                    .child(self.default_channel.render(
                        "default-channel",
                        "Default channel",
                        channel,
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_channels(w, cx)),
                    ))
                    .child(ui::muted(
                        "New members start here, and everyone is in it.",
                        &theme,
                    )),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        button(
                            "save-overview",
                            "Save",
                            ButtonStyle::Primary,
                            &self.save,
                            &theme,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.save(cx))),
                    )
                    .when(self.just_saved, |d| {
                        d.child(
                            div()
                                .id("overview-saved")
                                .debug_selector(|| "overview-saved".into())
                                .role(Role::Status)
                                .aria_label("Changes saved")
                                .type_style(&typography::SMALL)
                                .text_color(c.success_text)
                                .child("Changes saved."),
                        )
                    }),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.overview", "the workspace overview", cx)
                    .denied("Changing the workspace needs the Manage workspace permission. Ask the owner.")
                    .empty(Icon::Settings, "Nothing to show", "This workspace has no details yet.")
                    .child(ui::body("overview-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
    }
}
