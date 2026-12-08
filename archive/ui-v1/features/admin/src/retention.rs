//! Retention (§6.3 "Settings: workspace"): how long messages are kept:
//! the workspace's default, and channels that keep theirs for longer or
//! shorter (add, change, remove). What gets deleted, and when, is said
//! plainly; legal holds win over all of it.
//!
//! Keys: the default (a select), each override's period and Remove, then
//! the new override's channel, period and "Add override".

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::heading;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::Severity;
use kizuna_ui_kit::status::{callout, inline_empty};
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::toolbar::actions;
use kizuna_ui_kit::{ActiveTheme, form};

use crate::model::Admin;

/// How long messages are kept.
pub const PERIODS: [&str; 4] = ["Keep forever", "1 year", "90 days", "30 days"];

struct Override {
    channel: &'static str,
    period: usize,
    picker: Select,
    remove: FocusHandle,
}

/// What a menu in this page is choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choosing {
    Default,
    Override(&'static str),
    NewChannel,
    NewPeriod,
}

pub struct Retention {
    admin: Entity<Admin>,
    default: usize,
    default_picker: Select,
    overrides: Vec<Override>,
    new_channel: Option<&'static str>,
    new_period: usize,
    channel_picker: Select,
    period_picker: Select,
    add: FocusHandle,
    menu: Slot<ContextMenu>,
    scroll: ScrollHandle,
}

impl Focusable for Retention {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.default_picker.focus.clone()
    }
}

impl Retention {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            admin,
            default: 1,
            default_picker: Select::new(cx),
            overrides: Vec::new(),
            new_channel: None,
            new_period: 2,
            channel_picker: Select::new(cx),
            period_picker: Select::new(cx),
            add: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            scroll: ScrollHandle::new(),
        };
        view.push("random", 3, cx);
        view.push("deploys", 2, cx);
        view.new_channel = view.free_channels().first().copied();
        view
    }

    fn push(&mut self, channel: &'static str, period: usize, cx: &mut App) {
        self.overrides.push(Override {
            channel,
            period,
            picker: Select::new(cx),
            remove: cx.focus_handle().tab_stop(true),
        });
    }

    /// The workspace's default ("1 year").
    #[must_use]
    pub fn default_period(&self) -> &'static str {
        PERIODS[self.default]
    }

    /// The overrides: (channel, period).
    #[must_use]
    pub fn overrides(&self) -> Vec<(&'static str, &'static str)> {
        self.overrides
            .iter()
            .map(|o| (o.channel, PERIODS[o.period]))
            .collect()
    }

    /// Channels without an override.
    fn free_channels(&self) -> Vec<&'static str> {
        mock::channels()
            .map(|c| c.id)
            .filter(|id| self.overrides.iter().all(|o| o.channel != *id))
            .collect()
    }

    fn record(&self, target: &str, before: &str, after: &str, cx: &mut Context<Self>) {
        self.admin.update(cx, |a, cx| {
            a.record(
                "Changed retention",
                target,
                vec![("Keep messages", before.to_owned(), after.to_owned())],
            );
            cx.notify();
        });
    }

    fn open(&mut self, what: Choosing, window: &mut Window, cx: &mut Context<Self>) {
        let (label, items, at): (String, Vec<MenuItem>, _) = match what {
            Choosing::NewChannel => (
                "Channel".into(),
                self.free_channels()
                    .into_iter()
                    .map(|c| MenuItem::new(c, format!("#{c}")).checked(self.new_channel == Some(c)))
                    .collect(),
                self.channel_picker.at.get(),
            ),
            _ => {
                let (current, at) = match what {
                    Choosing::Default => (self.default, self.default_picker.at.get()),
                    Choosing::Override(c) => {
                        let Some(o) = self.overrides.iter().find(|o| o.channel == c) else {
                            return;
                        };
                        (o.period, o.picker.at.get())
                    }
                    _ => (self.new_period, self.period_picker.at.get()),
                };
                (
                    "Keep messages".into(),
                    PERIODS
                        .iter()
                        .enumerate()
                        .map(|(i, p)| MenuItem::new(i.to_string(), *p).checked(i == current))
                        .collect(),
                    at,
                )
            }
        };
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            label,
            items,
            at,
            window,
            cx,
            move |v, id, _, cx| {
                if what == Choosing::NewChannel {
                    v.new_channel = mock::channels().find(|c| c.id == id).map(|c| c.id);
                    return;
                }
                let Ok(i) = id.parse::<usize>() else {
                    return;
                };
                let i = i.min(PERIODS.len() - 1);
                match what {
                    Choosing::Default => {
                        let before = PERIODS[v.default];
                        v.default = i;
                        v.record("Workspace default", before, PERIODS[i], cx);
                    }
                    Choosing::Override(c) => {
                        if let Some(o) = v.overrides.iter_mut().find(|o| o.channel == c) {
                            let before = PERIODS[o.period];
                            o.period = i;
                            v.record(&format!("#{c}"), before, PERIODS[i], cx);
                        }
                    }
                    _ => v.new_period = i,
                }
            },
        );
    }

    /// Adds the new override.
    pub fn add_override(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.new_channel else {
            return;
        };
        let period = self.new_period;
        self.push(channel, period, cx);
        self.record(
            &format!("#{channel}"),
            "Workspace default",
            PERIODS[period],
            cx,
        );
        self.new_channel = self.free_channels().first().copied();
        if self.new_channel.is_none() {
            window.focus(&self.default_picker.focus, cx);
        }
        cx.notify();
    }

    /// Removes channel `channel`'s override (it follows the default again).
    pub fn remove_override(&mut self, channel: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.overrides.iter().position(|o| o.channel == channel) else {
            return;
        };
        let gone = self.overrides.remove(at);
        self.record(
            &format!("#{}", gone.channel),
            PERIODS[gone.period],
            "Workspace default",
            cx,
        );
        if self.new_channel.is_none() {
            self.new_channel = Some(gone.channel);
        }
        window.focus(&self.add, cx);
        cx.notify();
    }
}

impl Render for Retention {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let rows: Vec<_> = self
            .overrides
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let channel = o.channel;
                card::panel_row(i == 0, &theme)
                    .id(("retention-override", i))
                    .role(Role::ListItem)
                    .aria_label(format!("#{channel}: {}", PERIODS[o.period]))
                    .child(icon::icon(Icon::Hash, c.text_muted))
                    .child(
                        form::setting_row(
                            channel,
                            None,
                            actions()
                                .child(o.picker.render(
                                    ("retention-period", i),
                                    format!("Keep messages in #{channel}"),
                                    PERIODS[o.period],
                                    open,
                                    &theme,
                                    cx.listener(move |v, _, w, cx| {
                                        v.open(Choosing::Override(channel), w, cx);
                                    }),
                                ))
                                .child(
                                    button(
                                        ("retention-remove", i),
                                        format!("Remove #{channel}"),
                                        ButtonStyle::Secondary,
                                        &o.remove,
                                        &theme,
                                    )
                                    .compact()
                                    .on_click(cx.listener(
                                        move |v, _: &ClickEvent, w, cx| {
                                            v.remove_override(channel, w, cx);
                                        },
                                    )),
                                ),
                            &theme,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
            })
            .collect();
        let none = rows.is_empty();
        let new_channel = self
            .new_channel
            .map_or_else(|| "No channels left".to_owned(), |c| format!("#{c}"));
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::page_title(
                "retention",
                "Retention",
                Some("How long messages are kept before they're deleted for everyone.".into()),
                &theme,
            ))
            .child(
                card::panel(&theme)
                    .id("retention-explained")
                    .role(Role::Note)
                    .aria_label("What gets deleted")
                    .gap(px(space::S2))
                    .child(heading::section_heading("retention-what", "What gets deleted", &theme))
                    .child(form::hint(
                        "retention-what-1",
                        "When a message is older than the period, it's deleted for everyone, with its files, reactions and thread replies. Deletion runs every night at 02:00 and can't be undone.",
                        &theme,
                    ))
                    .child(form::hint(
                        "retention-what-2",
                        "Pinned messages and the audit log are deleted too. Messages under a legal hold are kept until the hold is released, whatever is set here.",
                        &theme,
                    )),
            )
            .child(form::field(
                "Workspace default",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(space::S1))
                    .child(self.default_picker.render(
                        "retention-default",
                        "Workspace default",
                        PERIODS[self.default],
                        open,
                        &theme,
                        cx.listener(|v, _, w, cx| v.open(Choosing::Default, w, cx)),
                    ))
                    .child(text::muted("Every channel without an override.", &theme)),
                &theme,
            ))
            .when(self.default == 3, |d| {
                d.child(callout(
                    "retention-short",
                    Severity::Warning,
                    "30 days is short: anything older goes tonight.",
                    &theme,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading("retention-overrides-title", "Channel overrides", &theme))
                    .child(
                        card::table(&theme)
                            .id("retention-overrides")
                            .role(Role::List)
                            .aria_label(format!("Channel overrides, {}", self.overrides.len()))
                            .children(rows)
                            .when(none, |d| {
                                d.child(inline_empty(
                                    "No overrides: every channel follows the default.",
                                    &theme,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(space::S2))
                            .child(form::field(
                                "Channel",
                                self.channel_picker.render(
                                    "retention-new-channel",
                                    "Channel",
                                    new_channel,
                                    open,
                                    &theme,
                                    cx.listener(|v, _, w, cx| v.open(Choosing::NewChannel, w, cx)),
                                ),
                                &theme,
                            ))
                            .child(form::field(
                                "Keep messages",
                                self.period_picker.render(
                                    "retention-new-period",
                                    "Keep messages",
                                    PERIODS[self.new_period],
                                    open,
                                    &theme,
                                    cx.listener(|v, _, w, cx| v.open(Choosing::NewPeriod, w, cx)),
                                ),
                                &theme,
                            ))
                            .child(
                                button(
                                    "retention-add",
                                    "Add override",
                                    ButtonStyle::Secondary,
                                    &self.add,
                                    &theme,
                                )
                                .disabled(self.new_channel.is_none())
                                .on_click(cx.listener(|v, _, w, cx| v.add_override(w, cx))),
                            ),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.retention", "retention settings", cx)
                    .empty(
                        Icon::Clock,
                        "Messages are kept forever",
                        "Set a period to delete old messages automatically.",
                    )
                    .denied("Retention is set by the workspace owner. Ask Ada Okafor.")
                    .child(page_body("retention-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
    }
}
