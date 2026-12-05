//! Channel access (§6.3 "Settings: workspace"): who can see a channel, post
//! in it and manage it, the way documents are shared. Each line is a role
//! or a person with one level, Can see, Can post or Can manage, for good
//! or until a time. A channel is public when Member (everyone) is on its
//! list. Nothing is denied line by line (slice 2.9, Zanzibar-native): to
//! quiet someone here for a while, mute them.
//!
//! Keys: the channel (a select), the list (one tab stop: ↑ ↓ choose), "Add
//! people or roles" (a menu), "Remove" (asks first), the chosen line's
//! level and how long (one tab stop each: ← → choose), then mutes: the
//! muted list, "Mute for" (← →), "Mute someone" (a menu) and "Unmute".

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::badge;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::{self, list_box};
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::focus::{self, ROVING, ROVING_ROW, RovingList, Step};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{columns, page_body};
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::segmented::{segment, segmented};
use kizuna_ui_kit::status::inline_empty;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, SelectFirst, SelectLast, SelectNext, SelectPrev, Theme};
use kizuna_ui_kit::{form, heading};

use crate::model::{Access, Admin, Level, MUTES, Mute, UNTIL, Who, timeout_until};
use crate::ui::{self, Ask};

/// A row of choices, one tab stop (← → choose).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Level,
    Until,
    MuteFor,
}

pub struct ChannelAccess {
    admin: Entity<Admin>,
    channel: &'static str,
    channel_picker: Select,
    list: FocusHandle,
    /// The chosen line.
    active: usize,
    add: Select,
    remove: FocusHandle,
    level: RovingList,
    until: RovingList,
    mutes: FocusHandle,
    /// The chosen mute.
    muted: usize,
    mute_for: RovingList,
    /// How long the next mute lasts (into [`MUTES`]).
    mute_minutes: usize,
    mute_add: Select,
    unmute: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for ChannelAccess {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.channel_picker.focus.clone()
    }
}

fn choices<'a>(
    labels: impl Iterator<Item = &'a str> + Clone,
    row: &str,
    cx: &mut Context<ChannelAccess>,
) -> RovingList {
    let list = RovingList::new(
        labels.clone().map(|l| l.to_owned().into()).collect(),
        true,
        cx,
    );
    for (i, label) in labels.enumerate() {
        let name = format!("option:{row}: {label}");
        focus::name_with(&list.handle(i), move || name.clone(), cx);
    }
    list
}

/// Everyone but you, (id, name): who can be added or muted.
fn others() -> impl Iterator<Item = (&'static str, &'static str)> {
    mock::PEOPLE
        .iter()
        .filter(|p| p.id != mock::ME)
        .map(|p| (p.id, p.name))
}

/// Person `id` as one of [`others`].
fn other(id: &str) -> Option<&'static str> {
    others().find(|(p, _)| *p == id).map(|(p, _)| p)
}

impl ChannelAccess {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let level = choices(Level::ALL.iter().map(|l| l.label()), "Access", cx);
        let until = choices(UNTIL.iter().map(|(l, _)| *l), "For how long", cx);
        let mute_for = choices(MUTES.iter().map(|(l, _)| *l), "Mute for", cx);
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:People and roles", cx);
        let mutes = cx.focus_handle().tab_stop(true);
        focus::name(&mutes, "list:Muted", cx);
        let observed = cx.observe(&admin, |_, _, cx| cx.notify());
        Self {
            admin,
            channel: "security",
            channel_picker: Select::new(cx),
            list,
            active: 0,
            add: Select::new(cx),
            remove: cx.focus_handle().tab_stop(true),
            level,
            until,
            mutes,
            muted: 0,
            mute_for,
            mute_minutes: 0,
            mute_add: Select::new(cx),
            unmute: cx.focus_handle().tab_stop(true),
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

    /// The channel's lines, as shown: "Admin: Can post".
    #[must_use]
    pub fn lines(&self, cx: &App) -> Vec<String> {
        let admin = self.admin.read(cx);
        admin
            .access_of(self.channel)
            .iter()
            .map(|a| format!("{}: {}", admin.who_name(&a.who), a.describe()))
            .collect()
    }

    /// The chosen line.
    #[must_use]
    pub fn active(&self, cx: &App) -> Option<Access> {
        self.admin
            .read(cx)
            .access_of(self.channel)
            .get(self.active)
            .cloned()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn len(&self, cx: &App) -> usize {
        self.admin.read(cx).access_of(self.channel).len()
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.active = ix.min(self.len(cx).saturating_sub(1));
        cx.notify();
    }

    fn choose_mute(&mut self, ix: usize, cx: &mut Context<Self>) {
        let len = self.admin.read(cx).mutes_of(self.channel).len();
        self.muted = ix.min(len.saturating_sub(1));
        cx.notify();
    }

    fn roving(&mut self, row: Row) -> &mut RovingList {
        match row {
            Row::Level => &mut self.level,
            Row::Until => &mut self.until,
            Row::MuteFor => &mut self.mute_for,
        }
    }

    fn pick(&mut self, row: Row, i: usize, cx: &mut Context<Self>) {
        let (channel, at) = (self.channel, self.active);
        match row {
            Row::Level => self.admin.update(cx, |a, cx| {
                a.set_level(channel, at, Level::ALL[i]);
                cx.notify();
            }),
            Row::Until => self.admin.update(cx, |a, cx| {
                a.set_until(channel, at, UNTIL[i].1);
                cx.notify();
            }),
            Row::MuteFor => {
                self.mute_minutes = i;
                cx.notify();
            }
        }
    }

    fn step(&mut self, row: Row, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.roving(row).go(step, window, cx);
        self.pick(row, i, cx);
    }

    fn open_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = mock::channels()
            .map(|c| MenuItem::new(c.id, format!("#{}", c.name)).checked(c.id == self.channel))
            .collect();
        let at = self.channel_picker.at.get();
        open_below(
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
                    v.muted = 0;
                }
            },
        );
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let taken: Vec<String> = admin
            .access_of(self.channel)
            .iter()
            .map(|a| a.who.key())
            .collect();
        let roles = admin
            .roles
            .iter()
            .map(|r| (Who::Role(r.id.clone()), r.name.to_string(), "Roles"));
        let people = others().map(|(id, name)| (Who::Person(id), name.to_owned(), "People"));
        let items: Vec<MenuItem> = roles
            .chain(people)
            .filter(|(w, _, _)| !taken.contains(&w.key()))
            .map(|(w, n, g)| MenuItem::new(w.key(), n).group(g))
            .collect();
        let at = self.add.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Add to the channel",
            items,
            at,
            window,
            cx,
            |v, id, window, cx| {
                let who = if let Some(role) = id.strip_prefix("role:") {
                    Who::Role(role.to_owned().into())
                } else if let Some(p) = id.strip_prefix("person:").and_then(other) {
                    Who::Person(p)
                } else {
                    return;
                };
                let channel = v.channel;
                let at = v.admin.update(cx, |a, cx| {
                    let at = a.add_access(channel, who);
                    cx.notify();
                    at
                });
                v.active = at;
                window.focus(&v.list, cx);
            },
        );
    }

    /// Asks, then takes the chosen line off the channel.
    pub fn remove_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.active(cx) else {
            return;
        };
        let name = self.admin.read(cx).who_name(&line.who);
        let channel = self.channel;
        let what = match line.who {
            Who::Role(_) => format!(
                "People with {name} lose access to #{channel}, unless they have it another way."
            ),
            Who::Person(_) => {
                format!("{name} loses access to #{channel}, unless they have it through a role.")
            }
        };
        let ask = Ask::new(format!("Remove {name} from #{channel}?"), what, "Remove");
        let at = self.active;
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, _, cx| {
                v.admin.update(cx, |a, cx| {
                    a.remove_access(channel, at);
                    cx.notify();
                });
                v.choose(at, cx);
            },
        );
    }

    fn open_mute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let admin = self.admin.read(cx);
        let muted: Vec<&str> = admin
            .mutes_of(self.channel)
            .iter()
            .map(|m| m.person)
            .collect();
        let items: Vec<MenuItem> = others()
            .filter(|(id, _)| !muted.contains(id))
            .map(|(id, name)| MenuItem::new(id, name))
            .collect();
        let at = self.mute_add.at.get();
        let minutes = MUTES[self.mute_minutes].1;
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Mute in this channel",
            items,
            at,
            window,
            cx,
            move |v, id, window, cx| {
                let Some(person) = other(id) else {
                    return;
                };
                let channel = v.channel;
                let at = v.admin.update(cx, |a, cx| {
                    a.mute(channel, person, minutes);
                    cx.notify();
                    a.mutes_of(channel).len() - 1
                });
                v.muted = at;
                window.focus(&v.mutes, cx);
            },
        );
    }

    fn unmute_active(&mut self, cx: &mut Context<Self>) {
        let (channel, at) = (self.channel, self.muted);
        self.admin.update(cx, |a, cx| {
            a.unmute(channel, at);
            cx.notify();
        });
        self.choose_mute(at, cx);
    }

    fn access_list(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let admin = self.admin.read(cx);
        let list = admin.access_of(self.channel);
        let len = list.len();
        let rows: Vec<_> = list
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let active = i == self.active;
                let name = admin.who_name(&a.who);
                let (kind, mark) = match &a.who {
                    Who::Role(id) => (
                        "Role",
                        badge::dot(
                            admin
                                .role(id)
                                .map_or(c.text_muted, |r| r.colour.color(theme)),
                            10.0,
                        )
                        .mx(px(space::S1_5))
                        .into_any_element(),
                    ),
                    Who::Person(p) => (
                        "Person",
                        avatar(("access-avatar", i), *p, name.clone(), 20.0)
                            .decorative()
                            .into_any_element(),
                    ),
                };
                let what = a.describe();
                list_item(
                    ("access", i),
                    Role::ListBoxOption,
                    format!("{name}, {kind}, {what}"),
                )
                .density(Density::Tall)
                .debug_selector(move || format!("access-{i}"))
                .selected(active)
                .current(active)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(len)
                .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                    if let ClickEvent::Mouse(_) = e {
                        v.choose(i, cx);
                        w.focus(&v.list, cx);
                    }
                }))
                .child(mark)
                .child(text::two_lines(name, format!("{kind} · {what}"), theme))
            })
            .collect();
        list_box("access-list", "People and roles", theme)
            .track_focus(&self.list)
            .key_context(ROVING)
            .role(Role::ListBox)
            .min_h(px(48.0))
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
                d.child(inline_empty(
                    "Nobody: only the owner and people who can manage channels see it.",
                    theme,
                ))
            })
            .children(rows)
    }

    /// One row of choices (Access, For how long, Mute for).
    fn choice_row(
        &mut self,
        row: Row,
        label: &'static str,
        labels: &[&'static str],
        chosen: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let n = labels.len();
        let base = match row {
            Row::Level => 0,
            Row::Until => 10,
            Row::MuteFor => 20,
        };
        self.roving(row).select(chosen);
        let segments: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let handle = self.roving(row).handle(i);
                segment(("choice", base + i), *l, i == chosen)
                    .debug_selector(move || format!("choice-{base}-{i}"))
                    .focusable(&handle)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(n)
                    .on_click(cx.listener(move |v, _, _, cx| v.pick(row, i, cx)))
                    .child(*l)
            })
            .collect();
        segmented(("choices", base), label, theme)
            .key_context(ROVING_ROW)
            .on_action(cx.listener(move |v, _: &SelectNext, w, cx| v.step(row, Step::Next, w, cx)))
            .on_action(cx.listener(move |v, _: &SelectPrev, w, cx| v.step(row, Step::Prev, w, cx)))
            .on_action(
                cx.listener(move |v, _: &SelectFirst, w, cx| v.step(row, Step::First, w, cx)),
            )
            .on_action(cx.listener(move |v, _: &SelectLast, w, cx| v.step(row, Step::Last, w, cx)))
            .children(segments)
    }

    fn line_editor(
        &mut self,
        line: &Access,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Div> {
        let levels: Vec<&str> = Level::ALL.iter().map(|l| l.label()).collect();
        let lengths: Vec<&str> = UNTIL.iter().map(|(l, _)| *l).collect();
        let level = self.choice_row(Row::Level, "Access", &levels, line.level.index(), theme, cx);
        let chosen = line
            .until
            .as_ref()
            .and_then(|u| {
                UNTIL
                    .iter()
                    .position(|(_, m)| m.is_some_and(|m| timeout_until(m) == *u))
            })
            .unwrap_or(0);
        let until = self.choice_row(Row::Until, "For how long", &lengths, chosen, theme, cx);
        let help = match line.level {
            Level::See => "Sees the channel and reads its history.",
            Level::Post => "Sees it, posts, replies and reacts.",
            Level::Manage => "Everything, and changes the channel's settings and this list.",
        };
        vec![
            card::panel_row(false, theme).child(
                form::setting_row("Access", Some(help.into()), level, theme)
                    .flex_1()
                    .min_w_0(),
            ),
            card::panel_row(false, theme).child(
                form::setting_row("For how long", None, until, theme)
                    .flex_1()
                    .min_w_0(),
            ),
        ]
    }

    fn muted_list(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let admin = self.admin.read(cx);
        let mutes: Vec<(Mute, SharedString)> = admin
            .mutes_of(self.channel)
            .iter()
            .map(|m| (m.clone(), admin.who_name(&Who::Person(m.person))))
            .collect();
        let len = mutes.len();
        let rows: Vec<_> = mutes
            .iter()
            .enumerate()
            .map(|(i, (m, name))| {
                let active = i == self.muted;
                let until = format!("Muted until {}", m.until);
                list_item(("mute", i), Role::ListBoxOption, format!("{name}, {until}"))
                    .debug_selector(move || format!("mute-{i}"))
                    .selected(active)
                    .current(active)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(len)
                    .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                        if let ClickEvent::Mouse(_) = e {
                            v.choose_mute(i, cx);
                            w.focus(&v.mutes, cx);
                        }
                    }))
                    .child(avatar(("mute-avatar", i), m.person, name.clone(), 20.0).decorative())
                    .child(text::two_lines(name.clone(), until, theme))
            })
            .collect();
        list_box("mute-list", "Muted", theme)
            .track_focus(&self.mutes)
            .key_context(ROVING)
            .role(Role::ListBox)
            .min_h(px(40.0))
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| {
                let next = v.muted + 1;
                v.choose_mute(next, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| {
                let prev = v.muted.saturating_sub(1);
                v.choose_mute(prev, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.choose_mute(0, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.choose_mute(usize::MAX, cx)))
            .when(rows.is_empty(), |d| {
                let none = "Nobody is muted here.";
                d.child(text::spoken(inline_empty(none, theme), "mute-none", none))
            })
            .children(rows)
    }
}

impl Render for ChannelAccess {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for row in [Row::Level, Row::Until, Row::MuteFor] {
            self.roving(row).sync(window);
        }
        let theme = cx.theme().clone();
        let open = self.menu.is_open();
        let channel = format!("#{}", self.channel);
        let private = self.admin.read(cx).is_private(self.channel);
        let list = self.access_list(&theme, cx);
        let active = self.active(cx);
        let who = active
            .as_ref()
            .map(|a| self.admin.read(cx).who_name(&a.who));
        let editor = active.as_ref().map(|a| self.line_editor(a, &theme, cx));
        let mute_lengths: Vec<&str> = MUTES.iter().map(|(l, _)| *l).collect();
        let mute_for = self.mute_minutes;
        let mute_for = self.choice_row(
            Row::MuteFor,
            "Mute for",
            &mute_lengths,
            mute_for,
            &theme,
            cx,
        );
        let muted = self.muted_list(&theme, cx);
        let any_muted = !self.admin.read(cx).mutes_of(self.channel).is_empty();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::page_title(
                "channel-access",
                "Channel access",
                Some("Who can see a channel, post in it and manage it: roles, or people by name, for good or for a while. To quiet someone here for a while, mute them.".into()),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(text::secondary("Channel", &theme))
                    .child(self.channel_picker.render(
                        "access-channel",
                        "Channel",
                        channel.clone(),
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open_channels(w, cx)),
                    ))
                    .child(text::readable(
                        "channel-visibility",
                        if private {
                            "Private: only the people and roles below can see it."
                        } else {
                            "Public: everyone in the workspace can see it."
                        },
                        text::muted,
                        &theme,
                    )),
            )
            .child(
                columns()
                    .child(
                        div()
                            .w(px(260.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(space::S2))
                            .child(heading::section_heading(
                                "access-title",
                                format!("People and roles in {channel}"),
                                &theme,
                            ))
                            .child(list)
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(space::S2))
                                    .child(self.add.render(
                                        "add-access",
                                        "Add people or roles",
                                        "Add people or roles",
                                        open,
                                        &theme,
                                        cx.listener(|v, _, w, cx| v.open_add(w, cx)),
                                    ))
                                    .child(
                                        button(
                                            "remove-access",
                                            "Remove",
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
                        card::table(&theme)
                            .flex_1()
                            .min_w(px(340.0))
                            .child(card::panel_row(true, &theme).child(
                                heading::section_heading(
                                    "access-line-title",
                                    who.map_or_else(
                                        || "Access".to_owned(),
                                        |w| format!("{w} in {channel}"),
                                    ),
                                    &theme,
                                ),
                            ))
                            .children(editor.into_iter().flatten())
                            .when(active.is_none(), |d| {
                                d.child(inline_empty(
                                    "Add people or roles to say who can see and post here.",
                                    &theme,
                                ))
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading(
                        "mutes-title",
                        format!("Muted in {channel}"),
                        &theme,
                    ))
                    .child(text::readable(
                        "mute-help",
                        "Muted people still see the channel and read it, but don't post or react until it ends.",
                        text::muted,
                        &theme,
                    ))
                    .child(muted)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(space::S2))
                            .child(mute_for)
                            .child(self.mute_add.render(
                                "mute-someone",
                                "Mute someone",
                                "Mute someone",
                                open,
                                &theme,
                                cx.listener(|v, _, w, cx| v.open_mute(w, cx)),
                            ))
                            .child(
                                button(
                                    "unmute",
                                    "Unmute",
                                    ButtonStyle::Ghost,
                                    &self.unmute,
                                    &theme,
                                )
                                .disabled(!any_muted)
                                .on_click(cx.listener(|v, _, _, cx| v.unmute_active(cx))),
                            ),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.channel-access", "channel access", cx)
                    .empty(
                        Icon::Lock,
                        "No channels yet",
                        "Create a channel, then say who can see and post in it here.",
                    )
                    .denied("Changing who can use a channel needs the Manage channels permission. Ask a workspace admin.")
                    .child(page_body("channel-access-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
