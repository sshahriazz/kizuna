//! Legal holds (§6.3 "Settings: workspace"): holds keep every message and
//! file of their custodians in their channels, whatever retention says,
//! until released. Each shows its name, custodians, channels, when it was
//! made and whether it's active; Release asks first. "Create hold" takes a
//! name, custodians and channels.
//!
//! Keys: each active hold's Release, then the form: name, custodians (each
//! chip's remove button, "Add custodian"), channels (the same), "Create
//! hold".

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString, Styled, Window, div,
    prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, TypographyExt, form, typography};

use crate::model::{Admin, now_label};
use crate::ui::{self, Ask, Chips, Tone};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub name: SharedString,
    /// Person ids.
    pub custodians: Vec<&'static str>,
    /// Channel ids.
    pub channels: Vec<&'static str>,
    pub created: SharedString,
    pub active: bool,
}

fn holds() -> Vec<Hold> {
    vec![
        Hold {
            name: "Vendor dispute 2026".into(),
            custodians: vec!["mateo", "yusuf"],
            channels: vec!["dev-ops", "deploys"],
            created: "Yesterday 11:30".into(),
            active: true,
        },
        Hold {
            name: "Security review Q3".into(),
            custodians: vec!["elena"],
            channels: vec!["security"],
            created: "12 Sep".into(),
            active: false,
        },
    ]
}

pub struct LegalHolds {
    admin: Entity<Admin>,
    holds: Vec<Hold>,
    release: Vec<FocusHandle>,
    name: Entity<TextEditor>,
    custodians: Chips,
    channels: Chips,
    create: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for LegalHolds {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.read(cx).focus_handle().clone()
    }
}

impl LegalHolds {
    pub fn new(admin: Entity<Admin>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx
            .new(|cx| TextEditor::single_line("Hold name", cx).placeholder("What the hold is for"));
        let changed = cx.subscribe_in(&name, window, |_, _, _: &TextEditorEvent, _, cx| {
            cx.notify();
        });
        let holds = holds();
        Self {
            admin,
            release: holds
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            holds,
            name,
            custodians: Chips::new(&[], cx),
            channels: Chips::new(&[], cx),
            create: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: vec![changed],
        }
    }

    #[must_use]
    pub fn holds(&self) -> &[Hold] {
        &self.holds
    }

    fn can_create(&self, cx: &App) -> bool {
        !self.name.read(cx).editor().plain_text().trim().is_empty()
            && (!self.custodians.items.is_empty() || !self.channels.items.is_empty())
    }

    /// Asks, then releases hold `ix`.
    pub fn release(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hold) = self.holds.get(ix).filter(|h| h.active).cloned() else {
            return;
        };
        let ask = Ask::new(
            format!("Release “{}”?", hold.name),
            "Its messages follow the retention settings again: any past their period are deleted tonight.",
            "Release hold",
        );
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, _, cx| {
                if let Some(h) = v.holds.iter_mut().find(|h| h.name == hold.name) {
                    h.active = false;
                }
                v.admin.update(cx, |a, cx| {
                    a.record(
                        "Released legal hold",
                        &hold.name,
                        vec![("Status", "Active".to_owned(), "Released".to_owned())],
                    );
                    cx.notify();
                });
            },
        );
    }

    /// Creates a hold from the form, and clears it.
    pub fn create_hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_create(cx) {
            return;
        }
        let name = self.name.read(cx).editor().plain_text().trim().to_owned();
        let hold = Hold {
            name: name.clone().into(),
            custodians: self.custodians.ids(),
            channels: self.channels.ids(),
            created: now_label(),
            active: true,
        };
        let list = |ids: &[&str], f: fn(&str) -> String| {
            ids.iter().map(|i| f(i)).collect::<Vec<_>>().join(", ")
        };
        let changes = vec![
            (
                "Custodians",
                "—".to_owned(),
                list(&hold.custodians, ui::person_name),
            ),
            (
                "Channels",
                "—".to_owned(),
                list(&hold.channels, ui::channel_name),
            ),
        ];
        self.holds.insert(0, hold);
        self.release.insert(0, cx.focus_handle().tab_stop(true));
        self.admin.update(cx, |a, cx| {
            a.record("Created legal hold", &name, changes);
            cx.notify();
        });
        self.name
            .update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        self.custodians.clear();
        self.channels.clear();
        let field = self.name.read(cx).focus_handle().clone();
        window.focus(&field, cx);
        cx.notify();
    }

    fn open_custodians(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::PEOPLE
            .iter()
            .map(|p| MenuItem::new(p.id, p.name).checked(self.custodians.contains(p.id)))
            .collect();
        let at = self.custodians.add.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Custodians",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| v.custodians.toggle(mock::person_by_id(id).id, cx),
        );
    }

    fn open_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::channels()
            .map(|c| {
                MenuItem::new(c.id, format!("#{}", c.name)).checked(self.channels.contains(c.id))
            })
            .collect();
        let at = self.channels.add.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Channels",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| v.channels.toggle(mock::channel_by_id(id).id, cx),
        );
    }
}

impl Render for LegalHolds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let cards: Vec<_> = self
            .holds
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let custodians = h
                    .custodians
                    .iter()
                    .map(|p| ui::person_name(p))
                    .collect::<Vec<_>>()
                    .join(", ");
                let channels = h
                    .channels
                    .iter()
                    .map(|c| ui::channel_name(c))
                    .collect::<Vec<_>>()
                    .join(", ");
                let status = if h.active { "Active" } else { "Released" };
                ui::card(&theme)
                    .id(("hold", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, {status}, custodians: {custodians}, channels: {channels}, created {}",
                        h.name, h.created
                    ))
                    .p(px(space::S4))
                    .gap(px(space::S2))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S3))
                            .child(
                                div()
                                    .flex_1()
                                    .type_style(&typography::BODY_STRONG)
                                    .text_color(c.text_primary)
                                    .child(h.name.clone()),
                            )
                            .child(ui::status(
                                status,
                                if h.active { Tone::Good } else { Tone::Neutral },
                                &theme,
                            ))
                            .when(h.active, |d| {
                                d.child(
                                    button(
                                        ("hold-release", i),
                                        format!("Release {}", h.name),
                                        ButtonStyle::Secondary,
                                        &self.release[i],
                                        &theme,
                                    )
                                    .compact()
                                    .on_click(cx.listener(
                                        move |v, _: &ClickEvent, w, cx| {
                                            v.release(i, w, cx);
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(ui::muted("Custodians", &theme).w(px(96.0)).flex_none())
                            .children(h.custodians.iter().enumerate().map(|(j, p)| {
                                let person = mock::person_by_id(p);
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S1))
                                    .child(
                                        avatar(
                                            ("hold-custodian", i * 32 + j),
                                            person.id,
                                            person.name,
                                            20.0,
                                        )
                                        .decorative(),
                                    )
                                    .child(div().type_style(&typography::SMALL).child(person.name))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(ui::muted("Channels", &theme).w(px(96.0)).flex_none())
                            .children(
                                h.channels
                                    .iter()
                                    .map(|ch| ui::chip(ui::channel_name(ch), None, &theme)),
                            ),
                    )
                    .child(ui::muted(format!("Created {}", h.created), &theme))
            })
            .collect();
        let can = self.can_create(cx);
        let form_card = ui::card(&theme)
            .id("hold-form")
            .role(Role::Group)
            .aria_label("Create a hold")
            .p(px(space::S4))
            .gap(px(space::S4))
            .child(ui::section("hold-form-title", "Create a hold", &theme))
            .child(form::field("Name", self.name.clone(), &theme))
            .child(ui::chips(
                "hold-custodians",
                "Custodians",
                "Add custodian",
                &self.custodians,
                ui::person_name,
                &theme,
                cx,
                |v: &mut Self, id, _, cx| {
                    v.custodians.toggle(id, cx);
                    cx.notify();
                },
                |v: &mut Self, w, cx| v.open_custodians(w, cx),
            ))
            .child(ui::chips(
                "hold-channels",
                "Channels",
                "Add channel",
                &self.channels,
                ui::channel_name,
                &theme,
                cx,
                |v: &mut Self, id, _, cx| {
                    v.channels.toggle(id, cx);
                    cx.notify();
                },
                |v: &mut Self, w, cx| v.open_channels(w, cx),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        button(
                            "create-hold",
                            "Create hold",
                            ButtonStyle::Primary,
                            &self.create,
                            &theme,
                        )
                        .disabled(!can)
                        .on_click(cx.listener(|v, _, w, cx| v.create_hold(w, cx))),
                    )
                    .when(!can, |d| {
                        d.child(ui::muted(
                            "Give it a name and at least one custodian or channel.",
                            &theme,
                        ))
                    }),
            );
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "legal-holds",
                "Legal holds",
                "A hold keeps every message and file from its custodians in its channels, whatever the retention settings say, until it's released. Held messages are kept even if someone deletes them.",
                &theme,
            ))
            .child(
                div()
                    .id("holds")
                    .role(Role::List)
                    .aria_label(format!("Holds, {}", self.holds.len()))
                    .flex()
                    .flex_col()
                    .gap(px(space::S3))
                    .children(cards),
            )
            .child(form_card);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.legal-holds", "legal holds", cx)
                    .empty(
                        Icon::Lock,
                        "No legal holds",
                        "Create a hold to keep messages whatever the retention settings say.",
                    )
                    .denied("Legal holds are for compliance admins. Ask the workspace owner.")
                    .child(ui::body("holds-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
