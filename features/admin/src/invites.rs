//! Invites (§6.3 "Settings: workspace"): the invite links that work now:
//! code, who made it, uses (of the most allowed) and when it expires.
//! Revoke stops one (asks first). "Create invite" opens a short form (how
//! long it lasts, how many uses) and adds the new link to the top, ready
//! to copy.
//!
//! Keys: "Create invite" (then Expires, Max uses, Cancel, Create), "Copy
//! link" for a new one, then each invite's Revoke.

use gpui::{
    App, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, Focusable, InteractiveElement,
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
use kizuna_ui_kit::{ActiveTheme, TypographyExt, form, typography};

use crate::model::Admin;
use crate::ui::{self, Ask, Picker};

/// How long a new invite lasts.
pub const EXPIRY: [&str; 5] = ["30 minutes", "1 hour", "1 day", "7 days", "Never"];
/// How many times a new invite can be used.
pub const MAX_USES: [(&str, Option<u32>); 6] = [
    ("No limit", None),
    ("1 use", Some(1)),
    ("5 uses", Some(5)),
    ("10 uses", Some(10)),
    ("25 uses", Some(25)),
    ("100 uses", Some(100)),
];
/// Codes new invites get, in turn.
const NEW_CODES: [&str; 6] = [
    "kz-N3vH", "kz-b8Ze", "kz-T1wq", "kz-Hm4c", "kz-r9Ys", "kz-Lp6D",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub code: SharedString,
    /// Who made it (a person id).
    pub by: &'static str,
    pub uses: u32,
    pub max: Option<u32>,
    pub expires: SharedString,
}

impl Invite {
    /// "4 / 25", "12 / ∞".
    #[must_use]
    pub fn uses_label(&self) -> String {
        match self.max {
            Some(m) => format!("{} / {m}", self.uses),
            None => format!("{} / ∞", self.uses),
        }
    }

    /// The link to share (an example address, never a real one).
    #[must_use]
    pub fn link(&self) -> String {
        format!("https://chat.example.org/invite/{}", self.code)
    }
}

fn invites() -> Vec<Invite> {
    let invite = |code: &str, by, uses, max, expires: &str| Invite {
        code: code.to_owned().into(),
        by,
        uses,
        max,
        expires: expires.to_owned().into(),
    };
    vec![
        invite("kz-Q4mR", "mei", 4, Some(25), "In 7 days"),
        invite("kz-W7dK", "ada", 12, None, "Never"),
        invite("kz-p2Lx", "noah", 0, Some(1), "In 23 hours"),
    ]
}

pub struct Invites {
    admin: Entity<Admin>,
    invites: Vec<Invite>,
    /// Each invite's Revoke button.
    revoke: Vec<FocusHandle>,
    creating: bool,
    expiry: usize,
    max_uses: usize,
    made: usize,
    /// The invite just made, to copy.
    fresh: Option<SharedString>,
    copied: bool,
    create: FocusHandle,
    expiry_picker: Picker,
    uses_picker: Picker,
    cancel: FocusHandle,
    confirm_create: FocusHandle,
    copy: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
}

impl Focusable for Invites {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.create.clone()
    }
}

impl Invites {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let invites = invites();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            admin,
            revoke: invites.iter().map(|_| stop(cx)).collect(),
            invites,
            creating: false,
            expiry: 3,
            max_uses: 0,
            made: 0,
            fresh: None,
            copied: false,
            create: stop(cx),
            expiry_picker: Picker::new(cx),
            uses_picker: Picker::new(cx),
            cancel: stop(cx),
            confirm_create: stop(cx),
            copy: stop(cx),
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// The invites' codes, newest first.
    #[must_use]
    pub fn codes(&self) -> Vec<String> {
        self.invites.iter().map(|i| i.code.to_string()).collect()
    }

    #[must_use]
    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// Opens (or closes) the "Create invite" form.
    pub fn toggle_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.creating = !self.creating;
        if self.creating {
            self.fresh = None;
            window.focus(&self.expiry_picker.focus, cx);
        } else {
            window.focus(&self.create, cx);
        }
        cx.notify();
    }

    /// Makes an invite from the form.
    pub fn create_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code: SharedString = NEW_CODES[self.made % NEW_CODES.len()].into();
        self.made += 1;
        let (uses_label, max) = MAX_USES[self.max_uses];
        let expires = match EXPIRY[self.expiry] {
            "Never" => "Never".to_owned(),
            e => format!("In {e}"),
        };
        self.invites.insert(
            0,
            Invite {
                code: code.clone(),
                by: mock::ME,
                uses: 0,
                max,
                expires: expires.clone().into(),
            },
        );
        self.revoke.insert(0, cx.focus_handle().tab_stop(true));
        self.admin.update(cx, |a, cx| {
            a.record(
                "Created invite",
                &code,
                vec![
                    ("Max uses", "—".to_owned(), uses_label.to_owned()),
                    ("Expires", "—".to_owned(), expires),
                ],
            );
            cx.notify();
        });
        self.fresh = Some(code);
        self.copied = false;
        self.creating = false;
        window.focus(&self.copy, cx);
        cx.notify();
    }

    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self
            .fresh
            .as_ref()
            .and_then(|code| self.invites.iter().find(|i| &i.code == code))
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(invite.link()));
        self.copied = true;
        cx.notify();
    }

    /// Asks, then revokes invite `ix`.
    pub fn revoke(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(invite) = self.invites.get(ix).cloned() else {
            return;
        };
        let ask = Ask::new(
            format!("Revoke invite {}?", invite.code),
            "The link stops working at once. People who joined with it stay.",
            "Revoke invite",
        );
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, window, cx| {
                let Some(at) = v.invites.iter().position(|i| i.code == invite.code) else {
                    return;
                };
                let gone = v.invites.remove(at);
                v.revoke.remove(at);
                if v.fresh.as_ref() == Some(&gone.code) {
                    v.fresh = None;
                }
                v.admin.update(cx, |a, cx| {
                    a.record(
                        "Revoked invite",
                        &gone.code,
                        vec![("Uses", "—".to_owned(), gone.uses_label())],
                    );
                    cx.notify();
                });
                window.focus(&v.create, cx);
            },
        );
    }

    fn open_expiry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = EXPIRY
            .iter()
            .enumerate()
            .map(|(i, e)| MenuItem::new(i.to_string(), *e).checked(i == self.expiry))
            .collect();
        let at = self.expiry_picker.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Expires after",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    v.expiry = i.min(EXPIRY.len() - 1);
                }
            },
        );
    }

    fn open_uses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = MAX_USES
            .iter()
            .enumerate()
            .map(|(i, (l, _))| MenuItem::new(i.to_string(), *l).checked(i == self.max_uses))
            .collect();
        let at = self.uses_picker.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Max uses",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    v.max_uses = i.min(MAX_USES.len() - 1);
                }
            },
        );
    }
}

impl Render for Invites {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let form_box = self.creating.then(|| {
            ui::card(&theme)
                .id("invite-form")
                .role(Role::Group)
                .aria_label("New invite")
                .p(px(space::S4))
                .gap(px(space::S4))
                .child(ui::section("invite-form-title", "New invite", &theme))
                .child(
                    div()
                        .flex()
                        .gap(px(space::S4))
                        .child(form::field(
                            "Expires after",
                            self.expiry_picker.render(
                                "invite-expiry",
                                "Expires after",
                                EXPIRY[self.expiry],
                                open,
                                &theme,
                                cx.listener(|v, _, w, cx| v.open_expiry(w, cx)),
                            ),
                            &theme,
                        ))
                        .child(form::field(
                            "Max uses",
                            self.uses_picker.render(
                                "invite-uses",
                                "Max uses",
                                MAX_USES[self.max_uses].0,
                                open,
                                &theme,
                                cx.listener(|v, _, w, cx| v.open_uses(w, cx)),
                            ),
                            &theme,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(space::S2))
                        .child(
                            button(
                                "invite-cancel",
                                "Cancel",
                                ButtonStyle::Secondary,
                                &self.cancel,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, w, cx| v.toggle_form(w, cx))),
                        )
                        .child(
                            button(
                                "invite-create",
                                "Create",
                                ButtonStyle::Primary,
                                &self.confirm_create,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, w, cx| v.create_invite(w, cx))),
                        ),
                )
        });
        let fresh = self.fresh.clone().and_then(|code| {
            let invite = self.invites.iter().find(|i| i.code == code)?;
            Some(
                ui::card(&theme)
                    .id("invite-fresh")
                    .role(Role::Status)
                    .aria_label(format!("Invite {code} created"))
                    .p(px(space::S3))
                    .flex_row()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .type_style(&typography::BODY_STRONG)
                                    .child(format!("Invite {code} is ready")),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::CODE)
                                    .text_color(c.text_secondary)
                                    .child(invite.link()),
                            ),
                    )
                    .child(
                        button(
                            "invite-copy",
                            if self.copied { "Copied" } else { "Copy link" },
                            ButtonStyle::Secondary,
                            &self.copy,
                            &theme,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.copy_link(cx))),
                    ),
            )
        });
        let rows: Vec<_> = self
            .invites
            .iter()
            .enumerate()
            .map(|(i, inv)| {
                let by = mock::person_by_id(inv.by);
                let revoke = self.revoke[i].clone();
                ui::row(i == 0, &theme)
                    .id(("invite", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, by {}, used {}, expires: {}",
                        inv.code,
                        by.name,
                        inv.uses_label(),
                        inv.expires
                    ))
                    .child(
                        div()
                            .w(px(96.0))
                            .flex_none()
                            .type_style(&typography::CODE)
                            .text_color(c.text_primary)
                            .child(inv.code.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(avatar(("invite-by", i), by.id, by.name, 20.0).decorative())
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .child(by.name),
                            ),
                    )
                    .child(ui::muted(inv.uses_label(), &theme).w(px(72.0)).flex_none())
                    .child(
                        ui::muted(inv.expires.clone(), &theme)
                            .w(px(110.0))
                            .flex_none(),
                    )
                    .child(
                        button(
                            ("invite-revoke", i),
                            format!("Revoke {}", inv.code),
                            ButtonStyle::Ghost,
                            &revoke,
                            &theme,
                        )
                        .compact()
                        .fg(c.danger_text)
                        .on_click(cx.listener(move |v, _: &ClickEvent, w, cx| v.revoke(i, w, cx))),
                    )
            })
            .collect();
        let none = rows.is_empty();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::S4))
                    .child(div().flex_1().child(ui::title(
                        "invites",
                        "Invites",
                        "Links that let people join the workspace. Revoke one to stop it working.",
                        &theme,
                    )))
                    .child(
                        button(
                            "create-invite",
                            "Create invite",
                            if self.creating {
                                ButtonStyle::Secondary
                            } else {
                                ButtonStyle::Primary
                            },
                            &self.create,
                            &theme,
                        )
                        .aria_expanded(self.creating)
                        .on_click(cx.listener(|v, _, w, cx| v.toggle_form(w, cx))),
                    ),
            )
            .children(form_box)
            .children(fresh)
            .child(
                ui::card(&theme)
                    .id("invite-list")
                    .role(Role::List)
                    .aria_label(format!("Active invites, {}", self.invites.len()))
                    .children(rows)
                    .when(none, |d| {
                        d.child(div().p(px(space::S4)).child(ui::muted(
                            "No active invites. Create one to bring people in.",
                            &theme,
                        )))
                    }),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.invites", "invites", cx)
                    .empty(Icon::Users, "No invites", "Create an invite to bring people in.")
                    .denied("Managing invites needs the Manage invites permission. Ask a workspace admin.")
                    .child(ui::body("invites-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
