//! Invite modal (§6.3 "Overlays"): the content of the "Invite people"
//! dialog. The workspace's invite link with "Copy link", how long it lasts
//! and how often it can be used, and invites to people on the server by
//! username (each added one shows as a chip that removes it).
//!
//! Keys: "Copy link", "Expires after" and "Max uses" (menus), then the
//! username field (↑ ↓ move through the matches, Enter adds or removes the
//! highlighted one), then the chips.

use std::time::Duration;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::*, px,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Step};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, ListBox, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::divider;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, TextEditor, TextEditorEvent, TypographyExt, a11y, form, typography,
};

use crate::mock::{self, INVITE_LINK};

/// How long the link and invites last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expiry {
    HalfHour,
    Hour,
    Day,
    #[default]
    Week,
    Never,
}

impl Expiry {
    pub const ALL: [Self; 5] = [
        Self::HalfHour,
        Self::Hour,
        Self::Day,
        Self::Week,
        Self::Never,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::HalfHour => "30 minutes",
            Self::Hour => "1 hour",
            Self::Day => "1 day",
            Self::Week => "7 days",
            Self::Never => "Never",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::HalfHour => "30m",
            Self::Hour => "1h",
            Self::Day => "1d",
            Self::Week => "7d",
            Self::Never => "never",
        }
    }

    /// "expires after 7 days", "never expires".
    fn phrase(self) -> String {
        match self {
            Self::Never => "never expires".to_owned(),
            e => format!("expires after {}", e.label()),
        }
    }
}

/// How many times the link can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaxUses {
    #[default]
    NoLimit,
    Uses(u32),
}

impl MaxUses {
    pub const ALL: [Self; 6] = [
        Self::NoLimit,
        Self::Uses(1),
        Self::Uses(5),
        Self::Uses(10),
        Self::Uses(25),
        Self::Uses(100),
    ];

    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::NoLimit => "No limit".to_owned(),
            Self::Uses(1) => "1 use".to_owned(),
            Self::Uses(n) => format!("{n} uses"),
        }
    }

    fn id(self) -> String {
        match self {
            Self::NoLimit => "none".to_owned(),
            Self::Uses(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteEvent {
    /// The invitees or settings changed (the summary with them).
    Changed,
}

/// Which select's menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Select {
    Expiry,
    Uses,
}

pub struct InviteForm {
    copy_button: FocusHandle,
    copied: bool,
    _revert: Option<Task<()>>,
    expiry: Expiry,
    expiry_button: FocusHandle,
    expiry_at: TriggerBounds,
    max_uses: MaxUses,
    uses_button: FocusHandle,
    uses_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    field: Entity<TextEditor>,
    options: ListBox,
    invitees: Vec<&'static str>,
    chips: Vec<(&'static str, FocusHandle)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<InviteEvent> for InviteForm {}

impl Focusable for InviteForm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.copy_button.clone()
    }
}

fn items(selected: &[&str]) -> Vec<MenuItem> {
    mock::CANDIDATES
        .iter()
        .map(|p| {
            MenuItem::new(p.username, p.name)
                .detail(format!("@{}", p.username))
                .keywords(&[p.username])
                .checked(selected.contains(&p.username))
        })
        .collect()
}

impl InviteForm {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Invite by username", cx)
                .placeholder("Type a username")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.options.set_query(query.trim().trim_start_matches('@'));
                    cx.notify();
                }
                TextEditorEvent::Submit => view.toggle_active(cx),
            },
        );
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            copy_button: stop(cx),
            copied: false,
            _revert: None,
            expiry: Expiry::default(),
            expiry_button: stop(cx),
            expiry_at: TriggerBounds::default(),
            max_uses: MaxUses::default(),
            uses_button: stop(cx),
            uses_at: TriggerBounds::default(),
            menu: Slot::default(),
            field,
            options: ListBox::new(items(&[]), ""),
            invitees: Vec::new(),
            chips: Vec::new(),
            _subscriptions: vec![typed],
        }
    }

    /// The usernames invited, in order.
    #[must_use]
    pub fn invitees(&self) -> &[&'static str] {
        &self.invitees
    }

    #[must_use]
    pub fn expiry(&self) -> Expiry {
        self.expiry
    }

    #[must_use]
    pub fn max_uses(&self) -> MaxUses {
        self.max_uses
    }

    /// Whether "Copy link" just copied.
    #[must_use]
    pub fn copied(&self) -> bool {
        self.copied
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// The highlighted match.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        let id = self.options.active()?.id.clone();
        mock::candidate(&id).map(|c| c.username)
    }

    /// What "Send invites" does: "Sends invites to Rafael Costa and Zara
    /// Ali. They expire after 7 days."
    #[must_use]
    pub fn summary(&self) -> String {
        let names: Vec<&str> = self
            .invitees
            .iter()
            .filter_map(|u| mock::candidate(u).map(|c| c.name))
            .collect();
        let expiry = self.expiry.phrase();
        match names.split_last() {
            None => format!(
                "Add people by username, or share the link. The link {expiry}{}.",
                match self.max_uses {
                    MaxUses::NoLimit => String::new(),
                    m => format!(" or after {}", m.label()),
                }
            ),
            Some((only, [])) => format!("Sends an invite to {only}. It {expiry}."),
            Some((last, rest)) => format!(
                "Sends invites to {} and {last}. Each {expiry}.",
                rest.join(", ")
            ),
        }
    }

    /// Puts the link on the clipboard; the button says "Copied" for a while.
    pub fn copy_link(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(INVITE_LINK.to_owned()));
        self.copied = true;
        self._revert = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |v, cx| {
                v.copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn set_expiry(&mut self, expiry: Expiry, cx: &mut Context<Self>) {
        self.expiry = expiry;
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    pub fn set_max_uses(&mut self, uses: MaxUses, cx: &mut Context<Self>) {
        self.max_uses = uses;
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    /// Adds `username`, or takes them off.
    pub fn toggle(&mut self, username: &'static str, cx: &mut Context<Self>) {
        if let Some(at) = self.invitees.iter().position(|u| *u == username) {
            self.invitees.remove(at);
            self.chips.retain(|(u, _)| *u != username);
        } else {
            self.invitees.push(username);
            self.chips
                .push((username, cx.focus_handle().tab_stop(true)));
        }
        let pos = self.options.active_pos();
        let query = self.options.query().to_owned();
        self.options.set_items(items(&self.invitees), &query);
        self.options.select(pos);
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    fn toggle_active(&mut self, cx: &mut Context<Self>) {
        let Some(username) = self.active() else {
            return;
        };
        self.toggle(username, cx);
        if !self.options.query().is_empty() {
            self.field
                .update(cx, |t, cx| t.update_editor(cx, |e| e.clear()));
            self.options.set_query("");
        }
    }

    fn remove_chip(&mut self, username: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(username, cx);
        let field = self.field.read(cx).focus_handle().clone();
        window.focus(&field, cx);
    }

    fn open_select(&mut self, which: Select, window: &mut Window, cx: &mut Context<Self>) {
        let (label, at, items): (&'static str, _, Vec<MenuItem>) = match which {
            Select::Expiry => (
                "Expires after",
                self.expiry_at.get(),
                Expiry::ALL
                    .iter()
                    .map(|e| MenuItem::new(e.id(), e.label()).checked(*e == self.expiry))
                    .collect(),
            ),
            Select::Uses => (
                "Max uses",
                self.uses_at.get(),
                MaxUses::ALL
                    .iter()
                    .map(|m| MenuItem::new(m.id(), m.label()).checked(*m == self.max_uses))
                    .collect(),
            ),
        };
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below(label, items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.menu.close(window, cx);
            match which {
                Select::Expiry => {
                    if let Some(x) = Expiry::ALL.into_iter().find(|x| x.id() == id.as_ref()) {
                        v.set_expiry(x, cx);
                    }
                }
                Select::Uses => {
                    if let Some(m) = MaxUses::ALL.into_iter().find(|m| m.id() == id.as_ref()) {
                        v.set_max_uses(m, cx);
                    }
                }
            }
        });
        self.menu.keep(picked);
    }
}

impl Render for InviteForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let workspace = core::WORKSPACES[0].name;

        let copy_label = if self.copied { "Copied" } else { "Copy link" };
        let link = div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .child(
                div()
                    .id("invite-link")
                    .flex_1()
                    .min_w_0()
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .px(px(space::S3))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(c.border_subtle)
                    .bg(c.bg_sunken)
                    .overflow_hidden()
                    .type_style(&typography::CODE)
                    .text_color(c.text_primary)
                    .child(
                        div()
                            .truncate()
                            .child(a11y::text("invite-link-text", INVITE_LINK)),
                    ),
            )
            .child(
                button(
                    "copy-link",
                    copy_label,
                    if self.copied {
                        ButtonStyle::Secondary
                    } else {
                        ButtonStyle::Primary
                    },
                    &self.copy_button,
                    &theme,
                )
                .gap(px(space::S1_5))
                .child(icon::icon(
                    if self.copied { Icon::Check } else { Icon::Copy },
                    if self.copied {
                        c.success
                    } else {
                        c.text_on_accent
                    },
                ))
                .on_click(cx.listener(|v, _, _, cx| v.copy_link(cx))),
            );
        let select = |id: &'static str,
                      label: &'static str,
                      value: String,
                      handle: &FocusHandle,
                      at: &TriggerBounds,
                      which: Select,
                      cx: &mut Context<Self>| {
            div().flex_1().child(form::field(
                label,
                div()
                    .relative()
                    .flex()
                    .child(
                        select_button(id, label, value, handle, &theme)
                            .on_click(cx.listener(move |v, _, w, cx| v.open_select(which, w, cx))),
                    )
                    .child(at.track()),
                &theme,
            ))
        };
        let settings = div()
            .flex()
            .gap(px(space::S4))
            .child(select(
                "invite-expiry",
                "Expires after",
                self.expiry.label().to_owned(),
                &self.expiry_button.clone(),
                &self.expiry_at.clone(),
                Select::Expiry,
                cx,
            ))
            .child(select(
                "invite-uses",
                "Max uses",
                self.max_uses.label(),
                &self.uses_button.clone(),
                &self.uses_at.clone(),
                Select::Uses,
                cx,
            ));

        let chips: Vec<_> = self
            .chips
            .clone()
            .into_iter()
            .map(|(username, handle)| {
                let p = mock::candidate(username).expect("a candidate");
                focus::name(&handle, format!("button:Remove {}", p.name), cx);
                div()
                    .id(SharedString::from(format!("chip-{username}")))
                    .debug_selector(move || format!("chip-{username}"))
                    .track_focus(&handle)
                    .role(Role::Button)
                    .aria_label(format!("Remove {}", p.name))
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .h(px(28.0))
                    .pl(px(space::S0_5))
                    .pr(px(space::S2))
                    .rounded_full()
                    .bg(c.accent_subtle)
                    .text_color(c.accent_text)
                    .cursor_pointer()
                    .focus_glow(&theme)
                    .on_click(cx.listener(move |v, _, w, cx| v.remove_chip(username, w, cx)))
                    .child(
                        avatar(
                            SharedString::from(format!("chip-avatar-{username}")),
                            p.username,
                            p.name,
                            24.0,
                        )
                        .decorative(),
                    )
                    .child(div().type_style(&typography::SMALL).child(p.name))
                    .child(icon::icon(Icon::X, c.accent_text))
            })
            .collect();
        let active = self.options.active_pos();
        let options: Vec<_> = self
            .options
            .shown()
            .enumerate()
            .map(|(pos, item)| {
                let p = mock::candidate(&item.id).expect("a candidate");
                let on = item.checked == Some(true);
                let username = p.username;
                div()
                    .id(("candidate", pos))
                    .debug_selector(move || format!("candidate-{username}"))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{}, @{}", p.name, p.username))
                    .aria_selected(on)
                    .when(pos == active, |d| d.aria_active_descendant().bg(c.bg_hover))
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .px(px(space::S3))
                    .py(px(space::S1))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c.bg_hover))
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle(username, cx)))
                    .child(avatar(("candidate-avatar", pos), p.username, p.name, 24.0).decorative())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap(px(space::S2))
                            .child(
                                div()
                                    .type_style(&typography::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text_primary)
                                    .child(p.name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(format!("@{}", p.username)),
                            ),
                    )
                    .child(
                        div()
                            .size(px(18.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::SM))
                            .border_1()
                            .border_color(if on { c.accent_solid } else { c.border_control })
                            .when(on, |d| d.bg(c.accent_solid))
                            .when(on, |d| d.child(icon::icon(Icon::Check, c.text_on_accent))),
                    )
            })
            .collect();
        let none = options.is_empty();
        let summary = self.summary();

        screen::frame("overlays.invite", "invites", cx)
            .h_auto()
            .denied("Inviting people needs the Invite permission. Ask a workspace admin.")
            .child(
                div()
                    .id("invite-form")
                    .debug_selector(|| "invite-form".into())
                    .w(px(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                        v.options.step(Step::Next);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                        v.options.step(Step::Prev);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1_5))
                            .child(form::field("Invite link", link, &theme))
                            .child(form::hint(
                                "invite-link-hint",
                                format!("Anyone with the link can join {workspace}."),
                                &theme,
                            )),
                    )
                    .child(settings)
                    .child(divider(&theme))
                    .child(form::field(
                        "Invite by username",
                        self.field.clone(),
                        &theme,
                    ))
                    .when(!chips.is_empty(), |d| {
                        d.child(
                            div()
                                .id("invite-chips")
                                .role(Role::Group)
                                .aria_label("Invited")
                                .flex()
                                .flex_wrap()
                                .gap(px(space::S1_5))
                                .children(chips),
                        )
                    })
                    .child(
                        div()
                            .id("candidates")
                            .role(Role::ListBox)
                            .aria_label("People on this server")
                            .h(px(168.0))
                            .overflow_y_scroll()
                            .track_scroll(self.options.scroll_handle())
                            .flex()
                            .flex_col()
                            .gap(px(space::S0_5))
                            .children(options)
                            .when(none, |d| {
                                d.child(
                                    div()
                                        .p(px(space::S3))
                                        .type_style(&typography::SMALL)
                                        .text_color(c.text_muted)
                                        .child(
                                            "Nobody with that username. Share the link instead.",
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("invite-summary")
                            .role(Role::Status)
                            .aria_label(summary.clone())
                            .type_style(&typography::SMALL)
                            .text_color(c.text_secondary)
                            .child(summary),
                    ),
            )
            .children(self.menu.render())
    }
}
