//! Integrations (§6.3 "Settings: workspace"): incoming webhooks and bots:
//! name, channel, who added it, and a switch to turn it off. "Add webhook"
//! takes a name and a channel and shows the new webhook's address, with
//! Copy. Remove asks first.
//!
//! Keys: each integration's switch and Remove, then the form: name,
//! channel (a select), "Add webhook", and Copy once it's made.

use gpui::{
    App, AppContext as _, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, TypographyExt, form, typography};

use crate::model::Admin;
use crate::ui::{self, Ask, Picker};

/// Tokens new webhooks get, in turn (made up).
const TOKENS: [&str; 4] = ["Zq81mT4cXw", "pR3vN0aLke", "Hd72sYqB5j", "c9WmE1tKuf"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Webhook,
    Bot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Integration {
    pub name: SharedString,
    pub kind: Kind,
    pub channel: &'static str,
    /// Who added it (a person id).
    pub by: &'static str,
    pub enabled: bool,
}

struct Row {
    item: Integration,
    switch: FocusHandle,
    remove: FocusHandle,
}

pub struct Integrations {
    admin: Entity<Admin>,
    rows: Vec<Row>,
    name: Entity<TextEditor>,
    channel: &'static str,
    channel_picker: Picker,
    add: FocusHandle,
    copy: FocusHandle,
    /// The webhook just made: its name and address.
    fresh: Option<(SharedString, SharedString)>,
    copied: bool,
    made: usize,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for Integrations {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.rows.first().map_or_else(
            || self.name.read(cx).focus_handle().clone(),
            |r| r.switch.clone(),
        )
    }
}

impl Integrations {
    pub fn new(admin: Entity<Admin>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| {
            TextEditor::single_line("Webhook name", cx).placeholder("Like “Build status”")
        });
        let changed = cx.subscribe_in(&name, window, |_, _, _: &TextEditorEvent, _, cx| {
            cx.notify();
        });
        let mut view = Self {
            admin,
            rows: Vec::new(),
            name,
            channel: "deploys",
            channel_picker: Picker::new(cx),
            add: cx.focus_handle().tab_stop(true),
            copy: cx.focus_handle().tab_stop(true),
            fresh: None,
            copied: false,
            made: 0,
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: vec![changed],
        };
        for (name, kind, channel, by, enabled) in [
            ("Release notes", Kind::Webhook, "deploys", "mei", true),
            ("Status page", Kind::Webhook, "dev-ops", "mateo", true),
            ("Standup bot", Kind::Bot, "general", "noah", false),
        ] {
            view.push(
                Integration {
                    name: name.into(),
                    kind,
                    channel,
                    by,
                    enabled,
                },
                cx,
            );
        }
        view
    }

    fn push(&mut self, item: Integration, cx: &mut App) {
        self.rows.push(Row {
            item,
            switch: cx.focus_handle().tab_stop(true),
            remove: cx.focus_handle().tab_stop(true),
        });
    }

    #[must_use]
    pub fn integrations(&self) -> Vec<Integration> {
        self.rows.iter().map(|r| r.item.clone()).collect()
    }

    /// The new webhook's address, once made.
    #[must_use]
    pub fn fresh_url(&self) -> Option<SharedString> {
        self.fresh.as_ref().map(|(_, url)| url.clone())
    }

    fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get_mut(ix) else {
            return;
        };
        row.item.enabled = !row.item.enabled;
        let (name, on) = (row.item.name.clone(), row.item.enabled);
        let onoff = |b: bool| if b { "On" } else { "Off" }.to_owned();
        self.admin.update(cx, |a, cx| {
            a.record(
                "Updated integration",
                &name,
                vec![("Enabled", onoff(!on), onoff(on))],
            );
            cx.notify();
        });
        cx.notify();
    }

    /// Asks, then removes integration `ix`.
    pub fn remove(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.rows.get(ix).map(|r| r.item.clone()) else {
            return;
        };
        let what = match item.kind {
            Kind::Webhook => "Anything still posting to its address is turned away.",
            Kind::Bot => "It leaves every channel and stops replying.",
        };
        let ask = Ask::new(format!("Remove {}?", item.name), what, "Remove");
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, window, cx| {
                if let Some(at) = v.rows.iter().position(|r| r.item == item) {
                    v.rows.remove(at);
                }
                if v.fresh.as_ref().is_some_and(|(n, _)| *n == item.name) {
                    v.fresh = None;
                }
                v.admin.update(cx, |a, cx| {
                    a.record(
                        "Removed integration",
                        &item.name,
                        vec![("Channel", format!("#{}", item.channel), "—".to_owned())],
                    );
                    cx.notify();
                });
                let field = v.name.read(cx).focus_handle().clone();
                window.focus(&field, cx);
            },
        );
    }

    /// Adds a webhook from the form and shows its address.
    pub fn add_webhook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).editor().plain_text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let token = TOKENS[self.made % TOKENS.len()];
        self.made += 1;
        let url: SharedString =
            format!("https://chat.example.org/hooks/{}/{token}", self.channel).into();
        self.push(
            Integration {
                name: name.clone().into(),
                kind: Kind::Webhook,
                channel: self.channel,
                by: mock::ME,
                enabled: true,
            },
            cx,
        );
        let channel = self.channel;
        self.admin.update(cx, |a, cx| {
            a.record(
                "Added webhook",
                &name,
                vec![("Channel", "—".to_owned(), format!("#{channel}"))],
            );
            cx.notify();
        });
        self.name
            .update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        self.fresh = Some((name.into(), url));
        self.copied = false;
        window.focus(&self.copy, cx);
        cx.notify();
    }

    fn copy_url(&mut self, cx: &mut Context<Self>) {
        if let Some((_, url)) = &self.fresh {
            cx.write_to_clipboard(ClipboardItem::new_string(url.to_string()));
            self.copied = true;
            cx.notify();
        }
    }

    fn open_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::channels()
            .map(|c| MenuItem::new(c.id, format!("#{}", c.name)).checked(c.id == self.channel))
            .collect();
        let at = self.channel_picker.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Channel",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Some(c) = mock::channels().find(|c| c.id == id) {
                    v.channel = c.id;
                }
            },
        );
    }
}

impl Render for Integrations {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let it = &r.item;
                let by = mock::person_by_id(it.by);
                let kind = match it.kind {
                    Kind::Webhook => "Webhook",
                    Kind::Bot => "Bot",
                };
                ui::row(i == 0, &theme)
                    .id(("integration", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, {kind}, #{}, added by {}, {}",
                        it.name,
                        it.channel,
                        by.name,
                        if it.enabled { "on" } else { "off" }
                    ))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::MD))
                            .bg(c.bg_hover)
                            .child(icon::icon(
                                match it.kind {
                                    Kind::Webhook => Icon::ExternalLink,
                                    Kind::Bot => Icon::MessageSquare,
                                },
                                c.text_secondary,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .type_style(&typography::BODY_STRONG)
                                    .text_color(if it.enabled {
                                        c.text_primary
                                    } else {
                                        c.text_muted
                                    })
                                    .child(it.name.clone()),
                            )
                            .child(ui::muted(
                                format!("{kind} · #{} · added by {}", it.channel, by.name),
                                &theme,
                            )),
                    )
                    .child(
                        switch(
                            ("integration-on", i),
                            format!("{} on", it.name),
                            it.enabled,
                            &r.switch,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.toggle(i, cx))),
                    )
                    .child(
                        icon_button(
                            ("integration-remove", i),
                            Icon::Trash2,
                            format!("Remove {}", it.name),
                            &r.remove,
                            &theme,
                        )
                        .on_click(cx.listener(move |v, _: &ClickEvent, w, cx| v.remove(i, w, cx))),
                    )
            })
            .collect();
        let none = rows.is_empty();
        let can_add = !self.name.read(cx).editor().plain_text().trim().is_empty();
        let fresh = self.fresh.clone().map(|(name, url)| {
            div()
                .id("webhook-fresh")
                .role(Role::Status)
                .aria_label(format!("{name} is ready: {url}"))
                .flex()
                .flex_col()
                .gap(px(space::S1))
                .child(ui::muted(
                    format!("{name} is ready. Post JSON to this address; keep it secret."),
                    &theme,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .px(px(space::S2))
                                .py(px(space::S1_5))
                                .rounded(px(radius::MD))
                                .bg(c.bg_sunken)
                                .type_style(&typography::CODE)
                                .child(url),
                        )
                        .child(
                            button(
                                "webhook-copy",
                                if self.copied { "Copied" } else { "Copy" },
                                ButtonStyle::Secondary,
                                &self.copy,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, _, cx| v.copy_url(cx))),
                        ),
                )
        });
        let form_card = ui::card(&theme)
            .id("webhook-form")
            .role(Role::Group)
            .aria_label("Add a webhook")
            .p(px(space::S4))
            .gap(px(space::S4))
            .child(ui::section("webhook-form-title", "Add a webhook", &theme))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .flex_1()
                            .child(form::field("Name", self.name.clone(), &theme)),
                    )
                    .child(form::field(
                        "Channel",
                        self.channel_picker.render(
                            "webhook-channel",
                            "Channel",
                            format!("#{}", self.channel),
                            open,
                            &theme,
                            cx.listener(|v, _, w, cx| v.open_channels(w, cx)),
                        ),
                        &theme,
                    ))
                    .child(
                        button(
                            "add-webhook",
                            "Add webhook",
                            ButtonStyle::Primary,
                            &self.add,
                            &theme,
                        )
                        .disabled(!can_add)
                        .on_click(cx.listener(|v, _, w, cx| v.add_webhook(w, cx))),
                    ),
            )
            .children(fresh);
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "integrations",
                "Integrations",
                "Webhooks post into a channel from other tools; bots read and reply. Turn one off to pause it.",
                &theme,
            ))
            .child(
                ui::card(&theme)
                    .id("integration-list")
                    .role(Role::List)
                    .aria_label(format!("Integrations, {}", self.rows.len()))
                    .children(rows)
                    .when(none, |d| {
                        d.child(div().p(px(space::S4)).child(ui::muted(
                            "No integrations yet. Add a webhook to post from other tools.",
                            &theme,
                        )))
                    }),
            )
            .child(form_card);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.integrations", "integrations", cx)
.empty(Icon::ExternalLink, "No integrations yet", "Add a webhook to post from other tools.")
                    .denied("Integrations need the Manage integrations permission. Ask a workspace admin.")
                    .child(ui::body("integrations-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
