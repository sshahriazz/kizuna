//! Overview (§6.3 "Settings: workspace"): the workspace's name,
//! description and icon (its initials on a colour; "Change" picks the
//! colour), a few numbers about it, the channel new members land in, and
//! its owner. Save keeps the changes (and logs them). The owner is a
//! person, not a role; "Transfer ownership" (to an admin, asks first)
//! takes effect at once.
//!
//! Keys: name, description, "Change", the default channel (a select),
//! "Transfer ownership" (a select), Save.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, SharedString, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::initials;
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::media::monogram;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::live_line;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, TypographyExt, form, typography};

use crate::model::{Admin, Swatch, thousands};
use crate::ui::{self, Ask};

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
    change: Select,
    default_channel: Select,
    transfer: Select,
    save: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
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
            change: Select::new(cx),
            default_channel: Select::new(cx),
            transfer: Select::new(cx),
            save: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            dialog: Slot::default(),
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
        open_below(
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
        open_below(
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

impl Overview {
    /// Offers the admins (but the owner) to hand the workspace to.
    fn open_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let items = admin
            .everyone
            .iter()
            .filter(|p| p.id != admin.owner && admin.roles_of(p).iter().any(|r| r == "admin"))
            .map(|p| MenuItem::new(p.id, p.name))
            .collect();
        let at = self.transfer.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Transfer ownership to",
            items,
            at,
            window,
            cx,
            |v, id, window, cx| {
                let Some(to) = v
                    .admin
                    .read(cx)
                    .everyone
                    .iter()
                    .find(|p| p.id == id)
                    .copied()
                else {
                    return;
                };
                let ask = Ask::new(
                    format!("Make {} the owner?", to.name),
                    format!(
                        "{} can then do everything here, and only they can hand it on. You keep your roles.",
                        to.name
                    ),
                    "Transfer ownership",
                );
                ui::confirm(
                    v,
                    |v: &mut Self| &mut v.dialog,
                    ask,
                    window,
                    cx,
                    move |v, _, cx| {
                        v.admin.update(cx, |a, cx| {
                            a.transfer_ownership(to.id);
                            cx.notify();
                        });
                    },
                );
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
                card::panel(&theme)
                    .id(("stat", i))
                    .role(Role::Group)
                    .aria_label(format!("{label}: {value}"))
                    .flex_1()
                    .child(text::muted(*label, &theme))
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
                monogram(letters.clone(), self.colour.color(&theme), 64.0, &theme)
                    .id("workspace-icon")
                    .role(Role::Image)
                    .aria_label(format!(
                        "Workspace icon: {letters} on {}",
                        self.colour.label()
                    )),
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
                    .child(text::muted("Its initials on a colour.", &theme)),
            );
        let channel = format!("#{}", self.channel);
        let owner = {
            let admin = self.admin.read(cx);
            admin.who_name(&crate::model::Who::Person(admin.owner))
        };
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::page_title(
                "overview",
                "Overview",
                Some("How the workspace looks to everyone in it.".into()),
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
                    .child(text::muted(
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
                            live_line("overview-saved", "Changes saved.", Tone::Good, &theme)
                                .debug_selector(|| "overview-saved".into())
                                .aria_label("Changes saved"),
                        )
                    }),
            )
            .child(form::field(
                "Owner",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(space::S1))
                    .child(text::readable("owner-name", owner, text::strong, &theme))
                    .child(self.transfer.render(
                        "transfer-ownership",
                        "Transfer ownership",
                        "Transfer ownership",
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_transfer(w, cx)),
                    ))
                    .child(text::muted(
                        "A person, not a role: the owner can always do everything.",
                        &theme,
                    )),
                &theme,
            ));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.overview", "the workspace overview", cx)
                    .denied("Changing the workspace needs the Manage workspace permission. Ask the owner.")
                    .empty(Icon::Settings, "Nothing to show", "This workspace has no details yet.")
                    .child(page_body("overview-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
