//! Channel permissions (§6.3 "Settings: workspace"): a channel's
//! overwrites. Each is for a role or a member and sets every permission to
//! Allow, Deny or Inherit (what their roles say). Deny beats a role's
//! allow; a member's overwrite beats their roles' ones.
//!
//! Keys: the channel (a select), the overwrites (one tab stop: ↑ ↓
//! choose), "Add overwrite" (a menu of roles and members), "Remove
//! overwrite" (asks first), then each permission's Allow / Inherit / Deny
//! (one tab stop per row: ← → choose).

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Toggled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, ROVING, ROVING_ROW, RovingList, Step};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, Theme, TypographyExt,
    typography,
};

use crate::model::{Admin, Overwrite, PERMISSIONS, Target, Tri};
use crate::ui::{self, Ask, Picker};

pub struct ChannelPermissions {
    admin: Entity<Admin>,
    channel: &'static str,
    channel_picker: Picker,
    list: FocusHandle,
    /// The chosen overwrite.
    active: usize,
    add: Picker,
    remove: FocusHandle,
    /// Each permission's Allow / Inherit / Deny.
    rows: Vec<RovingList>,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for ChannelPermissions {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.channel_picker.focus.clone()
    }
}

impl ChannelPermissions {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let rows = PERMISSIONS
            .iter()
            .map(|perm| {
                let list = RovingList::new(
                    Tri::ALL.iter().map(|t| t.label().into()).collect(),
                    true,
                    cx,
                );
                for (i, t) in Tri::ALL.iter().enumerate() {
                    focus::name(&list.handle(i), format!("option:{perm}: {}", t.label()), cx);
                }
                list
            })
            .collect();
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Overwrites", cx);
        let observed = cx.observe(&admin, |_, _, cx| cx.notify());
        Self {
            admin,
            channel: "security",
            channel_picker: Picker::new(cx),
            list,
            active: 0,
            add: Picker::new(cx),
            remove: cx.focus_handle().tab_stop(true),
            rows,
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: vec![observed],
        }
    }

    #[must_use]
    pub fn channel(&self) -> &'static str {
        self.channel
    }

    /// The channel's overwrites: who each is for, as shown.
    #[must_use]
    pub fn overwrites(&self, cx: &App) -> Vec<String> {
        let admin = self.admin.read(cx);
        admin
            .overwrites_of(self.channel)
            .iter()
            .map(|o| admin.target_name(&o.target).to_string())
            .collect()
    }

    /// The chosen overwrite.
    #[must_use]
    pub fn active(&self, cx: &App) -> Option<Overwrite> {
        self.admin
            .read(cx)
            .overwrites_of(self.channel)
            .get(self.active)
            .cloned()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn len(&self, cx: &App) -> usize {
        self.admin.read(cx).overwrites_of(self.channel).len()
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.active = ix.min(self.len(cx).saturating_sub(1));
        cx.notify();
    }

    fn set(&mut self, perm: usize, value: Tri, cx: &mut Context<Self>) {
        let (channel, active) = (self.channel, self.active);
        self.admin.update(cx, |a, cx| {
            let Some(o) = a
                .overwrites
                .get_mut(channel)
                .and_then(|l| l.get_mut(active))
            else {
                return;
            };
            let before = o.values[perm];
            if before == value {
                return;
            }
            o.values[perm] = value;
            let target = o.target.clone();
            let field = format!("{} · {}", a.target_name(&target), PERMISSIONS[perm]);
            a.record(
                "Updated channel permissions",
                &format!("#{channel}"),
                vec![(field, before.label().to_owned(), value.label().to_owned())],
            );
            cx.notify();
        });
    }

    fn step(&mut self, perm: usize, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.rows[perm].go(step, window, cx);
        self.set(perm, Tri::ALL[i], cx);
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
                    v.active = 0;
                }
            },
        );
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let taken: Vec<String> = admin
            .overwrites_of(self.channel)
            .iter()
            .map(|o| o.target.key())
            .collect();
        let roles = admin
            .roles
            .iter()
            .filter(|r| !r.is_owner())
            .map(|r| (Target::Role(r.id.clone()), r.name.to_string()));
        let people = mock::PEOPLE
            .iter()
            .filter(|p| p.id != mock::ME)
            .map(|p| (Target::Member(p.id), p.name.to_owned()));
        let items: Vec<MenuItem> = roles
            .map(|(t, n)| (t, n, "Roles"))
            .chain(people.map(|(t, n)| (t, n, "Members")))
            .filter(|(t, _, _)| !taken.contains(&t.key()))
            .map(|(t, n, g)| MenuItem::new(t.key(), n).group(g))
            .collect();
        let at = self.add.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Add an overwrite for",
            items,
            at,
            window,
            cx,
            |v, id, window, cx| {
                let target = if let Some(role) = id.strip_prefix("role:") {
                    Target::Role(role.to_owned().into())
                } else if let Some(p) = id.strip_prefix("member:") {
                    Target::Member(mock::person_by_id(p).id)
                } else {
                    return;
                };
                let channel = v.channel;
                let at = v.admin.update(cx, |a, cx| {
                    let name = a.target_name(&target);
                    let list = a.overwrites.entry(channel).or_default();
                    list.push(Overwrite::new(target));
                    let at = list.len() - 1;
                    a.record(
                        "Added overwrite",
                        &format!("#{channel}"),
                        vec![("Overwrite", "—".to_owned(), name.to_string())],
                    );
                    cx.notify();
                    at
                });
                v.active = at;
                window.focus(&v.list, cx);
            },
        );
    }

    /// Asks, then removes the chosen overwrite.
    pub fn remove_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = self.active(cx) else {
            return;
        };
        let name = self.admin.read(cx).target_name(&o.target);
        let channel = self.channel;
        let ask = Ask::new(
            format!("Remove the overwrite for {name}?"),
            format!("In #{channel}, {name} goes back to what their roles allow."),
            "Remove overwrite",
        );
        let at = self.active;
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, _, cx| {
                v.admin.update(cx, |a, cx| {
                    if let Some(list) = a.overwrites.get_mut(channel)
                        && at < list.len()
                    {
                        let gone = list.remove(at);
                        let name = a.target_name(&gone.target).to_string();
                        a.record(
                            "Removed overwrite",
                            &format!("#{channel}"),
                            vec![("Overwrite", name, "—".to_owned())],
                        );
                    }
                    cx.notify();
                });
                v.choose(at, cx);
            },
        );
    }

    fn overwrite_list(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let admin = self.admin.read(cx);
        let list = admin.overwrites_of(self.channel);
        let len = list.len();
        let rows: Vec<_> = list
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let active = i == self.active;
                let name = admin.target_name(&o.target);
                let (kind, mark) = match &o.target {
                    Target::Role(id) => (
                        "Role",
                        div()
                            .size(px(10.0))
                            .mx(px(space::S1_5))
                            .rounded_full()
                            .bg(admin
                                .role(id)
                                .map_or(c.text_muted, |r| r.colour.color(theme)))
                            .into_any_element(),
                    ),
                    Target::Member(p) => (
                        "Member",
                        avatar(("overwrite-avatar", i), *p, name.clone(), 20.0)
                            .decorative()
                            .into_any_element(),
                    ),
                };
                let n = o.changed();
                let changes = match n {
                    0 => "No changes".to_owned(),
                    1 => "1 change".to_owned(),
                    n => format!("{n} changes"),
                };
                div()
                    .id(("overwrite", i))
                    .debug_selector(move || format!("overwrite-{i}"))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{name}, {kind}, {changes}"))
                    .aria_selected(active)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(len)
                    .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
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
                            v.choose(i, cx);
                            w.focus(&v.list, cx);
                        }
                    }))
                    .child(mark)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::BODY)
                                    .text_color(c.text_primary)
                                    .child(name),
                            )
                            .child(ui::muted(format!("{kind} · {changes}"), theme)),
                    )
            })
            .collect();
        div()
            .id("overwrite-list")
            .track_focus(&self.list)
            .key_context(ROVING)
            .role(Role::ListBox)
            .aria_label("Overwrites")
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S1))
            .min_h(px(48.0))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .focus_glow_on(theme, c.bg_app)
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| {
                let next = v.active + 1;
                v.choose(next, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| {
                let prev = v.active.saturating_sub(1);
                v.choose(prev, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.choose(0, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.choose(usize::MAX, cx)))
            .when(rows.is_empty(), |d| {
                d.child(div().p(px(space::S2)).child(ui::muted(
                    "No overwrites: everyone has what their roles allow.",
                    theme,
                )))
            })
            .children(rows)
    }

    fn values(
        &mut self,
        o: &Overwrite,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let rows: Vec<_> = PERMISSIONS
            .iter()
            .enumerate()
            .map(|(p, perm)| {
                let value = o.values[p];
                self.rows[p].select(value.index());
                let segments: Vec<_> = Tri::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let on = *t == value;
                        let handle = self.rows[p].handle(i);
                        let (glyph, tint) = match t {
                            Tri::Allow => (Icon::Check, c.success),
                            Tri::Inherit => (Icon::Minus, c.text_muted),
                            Tri::Deny => (Icon::X, c.danger),
                        };
                        let t = *t;
                        div()
                            .id(("tri", p * 3 + i))
                            .debug_selector(move || format!("tri-{p}-{i}"))
                            .track_focus(&handle)
                            .role(Role::RadioButton)
                            .aria_label(t.label())
                            .aria_toggled(if on { Toggled::True } else { Toggled::False })
                            .aria_position_in_set(i + 1)
                            .aria_size_of_set(3)
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .h(px(28.0))
                            .px(px(space::S2))
                            .rounded(px(radius::SM))
                            .type_style(if on {
                                &typography::BODY_STRONG
                            } else {
                                &typography::BODY
                            })
                            .text_color(if on { c.text_primary } else { c.text_secondary })
                            .when(on, |d| d.bg(c.bg_selected))
                            .cursor_pointer()
                            .hover(|s| s.bg(c.bg_hover))
                            .focus_glow_on(theme, if on { c.bg_selected } else { c.bg_hover })
                            .on_click(cx.listener(move |v, _, _, cx| v.set(p, t, cx)))
                            .child(icon::icon(glyph, if on { tint } else { c.text_muted }))
                            .child(t.label())
                    })
                    .collect();
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .py(px(space::S1))
                    .when(p > 0, |d| d.border_t_1().border_color(c.border_subtle))
                    .child(
                        div()
                            .flex_1()
                            .type_style(&typography::BODY)
                            .text_color(c.text_primary)
                            .child(*perm),
                    )
                    .child(
                        div()
                            .id(("tri-group", p))
                            .key_context(ROVING_ROW)
                            .role(Role::RadioGroup)
                            .aria_label(*perm)
                            .flex()
                            .gap(px(space::S0_5))
                            .p(px(space::S0_5))
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(c.border_subtle)
                            .on_action(cx.listener(move |v, _: &SelectNext, w, cx| {
                                v.step(p, Step::Next, w, cx);
                            }))
                            .on_action(cx.listener(move |v, _: &SelectPrev, w, cx| {
                                v.step(p, Step::Prev, w, cx);
                            }))
                            .on_action(cx.listener(move |v, _: &SelectFirst, w, cx| {
                                v.step(p, Step::First, w, cx);
                            }))
                            .on_action(cx.listener(move |v, _: &SelectLast, w, cx| {
                                v.step(p, Step::Last, w, cx);
                            }))
                            .children(segments),
                    )
            })
            .collect();
        div().flex().flex_col().children(rows)
    }
}

impl Render for ChannelPermissions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for row in &mut self.rows {
            row.sync(window);
        }
        let theme = cx.theme().clone();
        let open = self.menu.is_open();
        let channel = format!("#{}", self.channel);
        let list = self.overwrite_list(&theme, cx);
        let active = self.active(cx);
        let target = active
            .as_ref()
            .map(|o| self.admin.read(cx).target_name(&o.target));
        let values = active.as_ref().map(|o| self.values(o, &theme, cx));
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "channel-permissions",
                "Channel permissions",
                "Overwrites change what a role or a member can do in one channel. Deny beats allow, and a member's overwrite beats their roles'.",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.colors.text_secondary)
                            .child("Channel"),
                    )
                    .child(self.channel_picker.render(
                        "perm-channel",
                        "Channel",
                        channel.clone(),
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_channels(w, cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .w(px(260.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(space::S2))
                            .child(ui::section("overwrites-title", format!("Overwrites in {channel}"), &theme))
                            .child(list)
                            .child(
                                div()
                                    .flex()
                                    .gap(px(space::S2))
                                    .child(self.add.render(
                                        "add-overwrite",
                                        "Add overwrite",
                                        "Add overwrite",
                                        open,
                                        &theme,
                                        cx.listener(|v, _, w, cx| v.open_add(w, cx)),
                                    ))
                                    .child(
                                        button(
                                            "remove-overwrite",
                                            "Remove overwrite",
                                            ButtonStyle::Ghost,
                                            &self.remove,
                                            &theme,
                                        )
                                        .disabled(active.is_none())
                                        .on_click(cx.listener(|v, _, w, cx| v.remove_active(w, cx))),
                                    ),
                            ),
                    )
                    .child(
                        ui::card(&theme)
                            .flex_1()
                            .min_w_0()
                            .p(px(space::S4))
                            .gap(px(space::S2))
                            .child(ui::section(
                                "overwrite-values-title",
                                target.map_or_else(
                                    || "Permissions".to_owned(),
                                    |t| format!("{t} in {channel}"),
                                ),
                                &theme,
                            ))
                            .children(values)
                            .when(active.is_none(), |d| {
                                d.child(ui::muted(
                                    "Add an overwrite to change what someone can do here.",
                                    &theme,
                                ))
                            }),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.channel-permissions", "channel permissions", cx)
.empty(Icon::Lock, "No overwrites anywhere", "Every channel follows the roles. Add an overwrite to change one.")
                    .denied("Changing channel permissions needs the Manage channels permission. Ask a workspace admin.")
                    .child(ui::body("channel-permissions-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
