//! Audit log viewer (§6.3 "Settings: workspace"): what admins and
//! moderators did, newest first: who, what, to what, when. Filter by who
//! and by what; open an entry to see each value before and after.
//!
//! Keys: the actor filter, the action filter (selects), then the entries
//! (one tab stop: ↑ ↓, Home / End; Enter opens or closes the details).

use std::collections::BTreeSet;

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, ROVING};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, TypographyExt,
    typography,
};

use crate::model::{Admin, Entry};
use crate::ui::{self, Picker};

pub struct AuditLog {
    admin: Entity<Admin>,
    /// Only this person's (a person id).
    actor: Option<&'static str>,
    /// Only this action.
    action: Option<SharedString>,
    /// The keyboard's place, among the entries shown.
    active: usize,
    /// Entries opened (indices into the whole log, counted from its
    /// oldest, so new entries don't shift them).
    open: BTreeSet<usize>,
    list: FocusHandle,
    actor_picker: Picker,
    action_picker: Picker,
    clear: FocusHandle,
    menu: Slot<ContextMenu>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for AuditLog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.actor_picker.focus.clone()
    }
}

impl AuditLog {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Audit log", cx);
        let observed = cx.observe(&admin, |_, _, cx| cx.notify());
        Self {
            admin,
            actor: None,
            action: None,
            active: 0,
            open: BTreeSet::new(),
            list,
            actor_picker: Picker::new(cx),
            action_picker: Picker::new(cx),
            clear: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: vec![observed],
        }
    }

    /// The entries shown (filtered), with each one's stable key.
    fn shown<'a>(&self, admin: &'a Admin) -> Vec<(usize, &'a Entry)> {
        let total = admin.log.len();
        admin
            .log
            .iter()
            .enumerate()
            .filter(|(_, e)| self.actor.is_none_or(|a| a == e.actor))
            .filter(|(_, e)| self.action.as_ref().is_none_or(|a| *a == e.action))
            .map(|(i, e)| (total - 1 - i, e))
            .collect()
    }

    /// How many entries are shown.
    #[must_use]
    pub fn count(&self, cx: &App) -> usize {
        self.shown(self.admin.read(cx)).len()
    }

    /// The highlighted entry: (actor, action, target).
    #[must_use]
    pub fn active_entry(&self, cx: &App) -> Option<(String, String, String)> {
        let admin = self.admin.read(cx);
        self.shown(admin).get(self.active).map(|(_, e)| {
            (
                e.actor.to_owned(),
                e.action.to_string(),
                e.target.to_string(),
            )
        })
    }

    /// Whether the highlighted entry's details are open.
    #[must_use]
    pub fn active_open(&self, cx: &App) -> bool {
        let admin = self.admin.read(cx);
        self.shown(admin)
            .get(self.active)
            .is_some_and(|(k, _)| self.open.contains(k))
    }

    /// Shows only `actor`'s entries (`None`: everyone's).
    pub fn filter_actor(&mut self, actor: Option<&'static str>, cx: &mut Context<Self>) {
        self.actor = actor;
        self.active = 0;
        cx.notify();
    }

    /// Shows only `action` entries (`None`: all).
    pub fn filter_action(&mut self, action: Option<SharedString>, cx: &mut Context<Self>) {
        self.action = action;
        self.active = 0;
        cx.notify();
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        let n = self.count(cx);
        self.active = to.min(n.saturating_sub(1));
        cx.notify();
    }

    /// Opens or closes the highlighted entry's details.
    pub fn toggle_active(&mut self, cx: &mut Context<Self>) {
        let key = {
            let admin = self.admin.read(cx);
            self.shown(admin).get(self.active).map(|(k, _)| *k)
        };
        if let Some(k) = key
            && !self.open.remove(&k)
        {
            self.open.insert(k);
        }
        cx.notify();
    }

    fn open_actors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let mut actors: Vec<&'static str> = Vec::new();
        for e in &admin.log {
            if !actors.contains(&e.actor) {
                actors.push(e.actor);
            }
        }
        actors.sort_by_key(|a| mock::person_by_id(a).name);
        let items = std::iter::once(MenuItem::new("", "Anyone").checked(self.actor.is_none()))
            .chain(actors.iter().map(|a| {
                MenuItem::new(*a, mock::person_by_id(a).name).checked(self.actor == Some(*a))
            }))
            .collect();
        let at = self.actor_picker.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Actor",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| {
                let actor = (!id.is_empty()).then(|| mock::person_by_id(id).id);
                v.filter_actor(actor, cx);
            },
        );
    }

    fn open_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let actions: BTreeSet<SharedString> = admin.log.iter().map(|e| e.action.clone()).collect();
        let items =
            std::iter::once(MenuItem::new("", "All actions").checked(self.action.is_none()))
                .chain(actions.iter().map(|a| {
                    MenuItem::new(a.clone(), a.clone()).checked(self.action.as_ref() == Some(a))
                }))
                .collect();
        let at = self.action_picker.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Action",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| {
                let action = (!id.is_empty()).then(|| SharedString::from(id.to_owned()));
                v.filter_action(action, cx);
            },
        );
    }
}

impl Render for AuditLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let focused = self.list.is_focused(window);
        let entries: Vec<(usize, Entry)> = {
            let admin = self.admin.read(cx);
            self.shown(admin)
                .into_iter()
                .map(|(k, e)| (k, e.clone()))
                .collect()
        };
        self.active = self.active.min(entries.len().saturating_sub(1));
        let n = entries.len();
        let rows: Vec<_> = entries
            .iter()
            .enumerate()
            .map(|(i, (key, e))| {
                let active = i == self.active;
                let expanded = self.open.contains(key);
                let actor = mock::person_by_id(e.actor);
                let detail = expanded.then(|| {
                    div()
                        .id(("audit-detail", i))
                        .debug_selector(move || format!("audit-detail-{i}"))
                        .role(Role::Table)
                        .aria_label("Changes")
                        .ml(px(space::S8))
                        .mb(px(space::S2))
                        .p(px(space::S3))
                        .flex()
                        .flex_col()
                        .gap(px(space::S1))
                        .rounded(px(radius::MD))
                        .bg(c.bg_sunken)
                        .children(e.changes.iter().enumerate().map(
                            |(j, (field, before, after))| {
                                div()
                                    .id(("audit-change", j))
                                    .role(Role::Row)
                                    .aria_label(format!("{field}: {before} to {after}"))
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S2))
                                    .type_style(&typography::SMALL)
                                    .child(
                                        div()
                                            .w(px(180.0))
                                            .flex_none()
                                            .text_color(c.text_secondary)
                                            .child(field.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_color(c.text_muted)
                                            .line_through()
                                            .child(before.clone()),
                                    )
                                    .child(icon::icon(Icon::ChevronRight, c.text_muted))
                                    .child(
                                        div()
                                            .text_color(c.text_primary)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(after.clone()),
                                    )
                            },
                        ))
                });
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(("audit", i))
                            .debug_selector(move || format!("audit-{i}"))
                            .role(Role::TreeItem)
                            .aria_label(format!(
                                "{} {}: {}, {}",
                                actor.name, e.action, e.target, e.time
                            ))
                            .aria_expanded(expanded)
                            .aria_selected(active)
                            .aria_position_in_set(i + 1)
                            .aria_size_of_set(n)
                            .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
                            .when(active && focused, |d| {
                                d.border_2().border_color(c.focus_ring)
                            })
                            .h(px(40.0))
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .px(px(space::S2))
                            .rounded(px(radius::MD))
                            .cursor_pointer()
                            .hover(|s| s.bg(c.bg_hover))
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                if let ClickEvent::Mouse(_) = e {
                                    v.active = i;
                                    v.toggle_active(cx);
                                    w.focus(&v.list, cx);
                                }
                            }))
                            .child(icon::icon(
                                if expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                c.text_muted,
                            ))
                            .child(
                                avatar(("audit-actor", i), actor.id, actor.name, 20.0).decorative(),
                            )
                            .child(
                                div()
                                    .w(px(120.0))
                                    .flex_none()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text_primary)
                                    .child(actor.name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_secondary)
                                    .child(format!("{} · {}", e.action, e.target)),
                            )
                            .child(ui::muted(e.time.clone(), &theme).flex_none()),
                    )
                    .children(detail)
            })
            .collect();
        let actor_label = self.actor.map_or("Anyone", |a| mock::person_by_id(a).name);
        let action_label = self.action.clone().unwrap_or_else(|| "All actions".into());
        let filtered = self.actor.is_some() || self.action.is_some();
        let none = rows.is_empty();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(ui::title(
                "audit-log",
                "Audit log",
                "What admins and moderators did, newest first. Open an entry to see what changed.",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(self.actor_picker.render(
                        "audit-actor-filter",
                        "Actor",
                        actor_label,
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_actors(w, cx)),
                    ))
                    .child(self.action_picker.render(
                        "audit-action-filter",
                        "Action",
                        action_label,
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_actions(w, cx)),
                    ))
                    .when(filtered, |d| {
                        d.child(
                            button(
                                "audit-clear",
                                "Clear filters",
                                ButtonStyle::Ghost,
                                &self.clear,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.actor = None;
                                v.action = None;
                                v.active = 0;
                                cx.notify();
                            })),
                        )
                    })
                    .child(div().flex_1())
                    .child(ui::muted(
                        if n == 1 {
                            "1 entry".to_owned()
                        } else {
                            format!("{n} entries")
                        },
                        &theme,
                    )),
            )
            .child(
                div()
                    .id("audit-list")
                    .track_focus(&self.list)
                    .key_context(ROVING)
                    .role(Role::Tree)
                    .aria_label("Audit log")
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .p(px(space::S1))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(c.border_subtle)
                    .focus_glow_on(&theme, c.bg_app)
                    .on_action(cx.listener(|v, _: &SelectNext, _, cx| {
                        let next = v.active + 1;
                        v.go(next, cx);
                    }))
                    .on_action(cx.listener(|v, _: &SelectPrev, _, cx| {
                        let prev = v.active.saturating_sub(1);
                        v.go(prev, cx);
                    }))
                    .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.go(0, cx)))
                    .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.go(usize::MAX, cx)))
                    .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                        if let ClickEvent::Keyboard(_) = e {
                            v.toggle_active(cx);
                        }
                    }))
                    .children(rows)
                    .when(none, |d| {
                        d.child(
                            div()
                                .p(px(space::S3))
                                .child(ui::muted("Nothing matches these filters.", &theme)),
                        )
                    }),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.audit-log", "the audit log", cx)
                    .empty(
                        Icon::Inbox,
                        "Nothing logged yet",
                        "Changes admins and moderators make show here.",
                    )
                    .denied(
                        "The audit log needs the View audit log permission. Ask a workspace admin.",
                    )
                    .child(ui::body("audit-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
    }
}
