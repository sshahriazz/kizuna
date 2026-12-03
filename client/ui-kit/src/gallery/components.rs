//! The component pages (slice 1.7): buttons, choices, people and status,
//! each in every state, all keyboard-operable and labelled.

use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, px,
};

use super::{Gallery, PEOPLE, caption, list, para, subheading};
use crate::avatar::{self, Presence, avatar, unread_dot, unread_pill};
use crate::button::{ButtonStyle, button, icon_button};
use crate::choice::{Check, checkbox, radio_group, select_button, switch, tab_panel, tabs};
use crate::focus::{self, Axis, RovingList};
use crate::icon::Icon;
use crate::menu::{ContextMenu, MenuEvent, MenuItem};
use crate::overlay::{Kind, Slot, TriggerBounds, tooltip};
use crate::status::{
    Severity, banner, divider, empty_state, error_state, labelled_divider, loading, progress,
    skeleton, spinner,
};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// Message display choices (the radio group).
pub const DISPLAY: [&str; 3] = ["Comfortable", "Compact", "Minimal"];
/// The demo channel's tabs.
pub const TABS: [&str; 3] = ["Messages", "Files", "Pins"];
/// Notification choices (the select): (menu id, label).
pub const NOTIFY: [(&str, &str); 3] = [
    ("notify-all", "All messages"),
    ("notify-mentions", "Mentions only"),
    ("notify-none", "Nothing"),
];
/// What "All notifications" stands for.
const KINDS: [&str; 3] = ["Mentions", "Replies", "Reactions"];
/// How long the loading button's save takes.
pub const SAVE_TIME: Duration = Duration::from_millis(1500);

/// The pages' controls and state.
pub(super) struct Components {
    primary: FocusHandle,
    secondary: FocusHandle,
    ghost: FocusHandle,
    danger: FocusHandle,
    compact: FocusHandle,
    archive: FocusHandle,
    save: FocusHandle,
    search: FocusHandle,
    settings: FocusHandle,
    bell: FocusHandle,
    pub(super) saving: bool,
    _saving: Option<Task<()>>,
    /// What the last button did.
    pub(super) pressed: Option<SharedString>,

    all: FocusHandle,
    kinds: [FocusHandle; 3],
    pub(super) kinds_on: [bool; 3],
    locked: FocusHandle,
    compact_mode: FocusHandle,
    pub(super) compact_on: bool,
    show_presence: FocusHandle,
    pub(super) presence_on: bool,
    cellular: FocusHandle,
    pub(super) display: RovingList,
    pub(super) display_selected: usize,
    pub(super) tabs: RovingList,
    pub(super) tab_selected: usize,
    select: FocusHandle,
    select_at: TriggerBounds,
    pub(super) select_menu: Slot<ContextMenu>,
    pub(super) notify: usize,

    retry: FocusHandle,
    write: FocusHandle,
    reload: FocusHandle,
    /// What the last status-page action did.
    pub(super) acted: Option<SharedString>,
}

impl Components {
    pub(super) fn new(cx: &mut Context<Gallery>) -> Self {
        let stop = |cx: &mut Context<Gallery>| cx.focus_handle().tab_stop(true);
        let labels = |items: &[&'static str]| items.iter().map(|&s| s.into()).collect();
        Self {
            primary: stop(cx),
            secondary: stop(cx),
            ghost: stop(cx),
            danger: stop(cx),
            compact: stop(cx),
            archive: stop(cx),
            save: stop(cx),
            search: stop(cx),
            settings: stop(cx),
            bell: stop(cx),
            saving: false,
            _saving: None,
            pressed: None,
            all: stop(cx),
            kinds: [stop(cx), stop(cx), stop(cx)],
            kinds_on: [true, false, false],
            locked: stop(cx),
            compact_mode: stop(cx),
            compact_on: false,
            show_presence: stop(cx),
            presence_on: true,
            cellular: stop(cx),
            display: RovingList::new(labels(&DISPLAY), true, cx),
            display_selected: 0,
            tabs: RovingList::new(labels(&TABS), true, cx),
            tab_selected: 0,
            select: stop(cx),
            select_at: TriggerBounds::default(),
            select_menu: Slot::default(),
            notify: 1,
            retry: stop(cx),
            write: stop(cx),
            reload: stop(cx),
            acted: None,
        }
    }

    /// Keeps the roving lists on what has focus (call at the start of render).
    pub(super) fn sync(&mut self, window: &Window) {
        self.display.sync(window);
        self.tabs.sync(window);
        // Tab enters a group at its selected item.
        if self.display.focused(window).is_none() {
            self.display.select(self.display_selected);
        }
        if self.tabs.focused(window).is_none() {
            self.tabs.select(self.tab_selected);
        }
    }

    /// The focused control of the pages, for [`Gallery::focused_name`].
    pub(super) fn focused_name(&self, window: &Window) -> Option<String> {
        if let Some(i) = self.display.focused(window) {
            return Some(format!("display:{}", DISPLAY[i]));
        }
        if let Some(i) = self.tabs.focused(window) {
            return Some(format!("tab:{}", TABS[i]));
        }
        let kinds = KINDS.iter().zip(&self.kinds).map(|(k, h)| (*k, h));
        [
            ("button:Send", &self.primary),
            ("button:Cancel", &self.secondary),
            ("button:Skip", &self.ghost),
            ("button:Delete channel", &self.danger),
            ("button:Reply", &self.compact),
            ("button:Archive", &self.archive),
            ("button:Save changes", &self.save),
            ("icon:Search", &self.search),
            ("icon:Settings", &self.settings),
            ("icon:Notifications", &self.bell),
            ("check:All notifications", &self.all),
            ("check:Direct messages", &self.locked),
            ("switch:Compact mode", &self.compact_mode),
            ("switch:Show presence", &self.show_presence),
            ("switch:Sync over cellular", &self.cellular),
            ("select:Notifications", &self.select),
            ("status:Retry now", &self.retry),
            ("status:Write a message", &self.write),
            ("status:Try again", &self.reload),
        ]
        .into_iter()
        .map(|(n, h)| (n.to_owned(), h))
        .chain(kinds.map(|(k, h)| (format!("check:{k}"), h)))
        .find(|(_, h)| h.is_focused(window))
        .map(|(name, _)| name)
    }

    /// "All notifications": on, off or mixed.
    #[must_use]
    pub(super) fn all_value(&self) -> Check {
        match self.kinds_on.iter().filter(|on| **on).count() {
            0 => Check::Off,
            n if n == KINDS.len() => Check::On,
            _ => Check::Mixed,
        }
    }
}

/// A row of controls that wraps.
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(px(space::S2))
}

/// A column of a page.
fn column() -> Div {
    div().flex().flex_col().gap(px(space::S3))
}

/// A one-line status a screen reader reads when it changes.
fn status_line(id: &'static str, text: SharedString, theme: &Theme) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Status)
        .aria_label(text.clone())
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_secondary)
        .child(text)
}

/// A click handler that reports `label` as pressed.
fn press(
    label: &'static str,
    cx: &mut Context<Gallery>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |g: &mut Gallery, _: &ClickEvent, _, cx| {
        g.pressed(format!("Pressed {label}"), cx);
    })
}

impl Gallery {
    fn pressed(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.parts.pressed = Some(what.into());
        cx.notify();
    }

    fn acted(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.parts.acted = Some(what.into());
        cx.notify();
    }

    /// "Save changes": loads for [`SAVE_TIME`], then says so.
    fn save(&mut self, cx: &mut Context<Self>) {
        self.parts.saving = true;
        self.parts.pressed = Some("Saving…".into());
        self.parts._saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_TIME).await;
            this.update(cx, |g, cx| {
                g.parts.saving = false;
                g.pressed("Saved", cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn open_notify_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.parts.select_at.get();
        let current = self.parts.notify;
        let items = || {
            NOTIFY
                .iter()
                .enumerate()
                .map(|(i, (id, label))| MenuItem::new(*id, *label).checked(i == current))
                .collect::<Vec<_>>()
        };
        let menu = self.parts.select_menu.open(
            Kind::Menu,
            |g: &mut Self| &mut g.parts.select_menu,
            move |window, cx| ContextMenu::below("Notifications", items(), trigger, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |g, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            if let Some(i) = NOTIFY.iter().position(|(n, _)| id.as_ref() == *n) {
                g.parts.notify = i;
            }
            g.parts.select_menu.close(window, cx);
            cx.notify();
        });
        self.parts.select_menu.keep(picked);
    }

    // ── Buttons ──────────────────────────────────────────────────────────────

    pub(super) fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let styles = row()
            .child(
                button("btn-send", "Send", ButtonStyle::Primary, &k.primary, &theme)
                    .on_click(press("Send", cx)),
            )
            .child(
                button(
                    "btn-cancel",
                    "Cancel",
                    ButtonStyle::Secondary,
                    &k.secondary,
                    &theme,
                )
                .on_click(press("Cancel", cx)),
            )
            .child(
                button("btn-skip", "Skip", ButtonStyle::Ghost, &k.ghost, &theme)
                    .on_click(press("Skip", cx)),
            )
            .child(
                button(
                    "btn-delete",
                    "Delete channel",
                    ButtonStyle::Danger,
                    &k.danger,
                    &theme,
                )
                .on_click(press("Delete channel", cx)),
            );
        let states = row()
            .child(
                button(
                    "btn-reply",
                    "Reply",
                    ButtonStyle::Secondary,
                    &k.compact,
                    &theme,
                )
                .compact()
                .on_click(press("Reply", cx)),
            )
            .child(tooltip(
                "tip-archive",
                "Only admins can archive channels",
                None,
                &k.archive,
                button(
                    "btn-archive",
                    "Archive",
                    ButtonStyle::Secondary,
                    &k.archive,
                    &theme,
                )
                .debug_selector(|| "btn-archive".into())
                .disabled(true)
                .on_click(press("Archive", cx)),
            ))
            .child(
                button(
                    "btn-save",
                    "Save changes",
                    ButtonStyle::Primary,
                    &k.save,
                    &theme,
                )
                .loading(k.saving)
                .on_click(cx.listener(|g, _, _, cx| g.save(cx))),
            );
        let icons = row()
            .gap(px(space::S1))
            .child(tooltip(
                "tip-search",
                "Search",
                None,
                &k.search,
                icon_button("icon-search", Icon::Search, "Search", &k.search, &theme)
                    .on_click(press("Search", cx)),
            ))
            .child(tooltip(
                "tip-settings",
                "Settings",
                None,
                &k.settings,
                icon_button(
                    "icon-settings",
                    Icon::Settings,
                    "Settings",
                    &k.settings,
                    &theme,
                )
                .on_click(press("Settings", cx)),
            ))
            .child(tooltip(
                "tip-bell",
                "Notifications are paused until 9:00",
                None,
                &k.bell,
                icon_button("icon-bell", Icon::BellOff, "Notifications", &k.bell, &theme)
                    .disabled(true),
            ));
        let pressed = k
            .pressed
            .clone()
            .unwrap_or_else(|| "Nothing pressed yet".into());
        column()
            .child(para(
                "buttons-intro",
                "Primary for the one main action, secondary for the rest, ghost for low emphasis, danger only for what can't be undone. Disabled buttons are skipped by Tab (a tooltip says why); a loading button keeps its place and its focus.",
                c.text_muted,
            ))
            .child(subheading("h-button-styles", "Styles"))
            .child(styles)
            .child(subheading("h-button-states", "Compact, disabled, loading"))
            .child(states)
            .child(subheading("h-icon-buttons", "Icon buttons"))
            .child(icons)
            .child(status_line("button-status", pressed, &theme))
    }

    // ── Choices ──────────────────────────────────────────────────────────────

    pub(super) fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let all = k.all_value();
        let checks = column()
            .gap(px(space::S0_5))
            .child(
                checkbox("cb-all", "All notifications", all, &k.all).on_click(cx.listener(
                    move |g, _, _, cx| {
                        let on = all.next() == Check::On;
                        g.parts.kinds_on = [on; 3];
                        cx.notify();
                    },
                )),
            )
            .child(column().gap(px(space::S0_5)).pl(px(space::S6)).children(
                KINDS.iter().enumerate().map(|(i, &kind)| {
                    let value = if k.kinds_on[i] { Check::On } else { Check::Off };
                    checkbox(("cb-kind", i), kind, value, &k.kinds[i]).on_click(cx.listener(
                        move |g, _, _, cx| {
                            g.parts.kinds_on[i] = !g.parts.kinds_on[i];
                            cx.notify();
                        },
                    ))
                }),
            ))
            .child(
                div().debug_selector(|| "cb-locked".into()).child(
                    checkbox(
                        "cb-locked",
                        "Direct messages (always on)",
                        Check::On,
                        &k.locked,
                    )
                    .disabled(true),
                ),
            );
        let switches = column()
            .gap(px(space::S0_5))
            .child(
                switch("sw-compact", "Compact mode", k.compact_on, &k.compact_mode).on_click(
                    cx.listener(|g, _, _, cx| {
                        g.parts.compact_on = !g.parts.compact_on;
                        cx.notify();
                    }),
                ),
            )
            .child(
                switch(
                    "sw-presence",
                    "Show presence",
                    k.presence_on,
                    &k.show_presence,
                )
                .on_click(cx.listener(|g, _, _, cx| {
                    g.parts.presence_on = !g.parts.presence_on;
                    cx.notify();
                })),
            )
            .child(div().debug_selector(|| "sw-cellular".into()).child(
                switch("sw-cellular", "Sync over cellular", false, &k.cellular).disabled(true),
            ));

        let this = cx.entity().downgrade();
        let display = radio_group(
            "display-group",
            "Message display",
            k.display.labels(),
            k.display_selected,
            &k.display,
            move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.parts.display_selected = i;
                    cx.notify();
                })
                .ok();
            },
            &theme,
        );
        let display = focus::roving(
            display,
            Axis::Both,
            |g: &mut Self| &mut g.parts.display,
            |g, i, _, _| g.parts.display_selected = i,
            cx,
        );

        let this = cx.entity().downgrade();
        let tab_list = tabs(
            "channel-tabs",
            "Channel",
            k.tabs.labels(),
            k.tab_selected,
            &k.tabs,
            move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.parts.tab_selected = i;
                    cx.notify();
                })
                .ok();
            },
            &theme,
        );
        let tab_list = focus::roving(
            tab_list,
            Axis::Horizontal,
            |g: &mut Self| &mut g.parts.tabs,
            |g, i, _, _| g.parts.tab_selected = i,
            cx,
        );
        let panel_text = match k.tab_selected {
            0 => "12 messages today, 3 of them unread.",
            1 => "3 files: design-review.pdf, tokens.json, gallery.png.",
            _ => "Nothing pinned yet. Pin a message to keep it here.",
        };
        let panel = tab_panel("channel-panel", TABS[k.tab_selected])
            .p(px(space::S3))
            .type_style(&typography::BODY)
            .text_color(c.text_secondary)
            .child(crate::a11y::text("channel-panel-text", panel_text));

        let select = select_button(
            "notify-select",
            "Notifications",
            NOTIFY[k.notify].1,
            &k.select,
            &theme,
        )
        .aria_expanded(k.select_menu.is_open())
        .child(k.select_at.track())
        .on_click(cx.listener(|g, _, window, cx| g.open_notify_menu(window, cx)));

        column()
            .child(para(
                "choices-intro",
                "Space toggles a checkbox or switch; a radio group and a tab list are one Tab stop each, and the arrow keys move and select inside them.",
                c.text_muted,
            ))
            .child(subheading("h-checkboxes", "Checkboxes"))
            .child(checks)
            .child(subheading("h-switches", "Switches"))
            .child(switches)
            .child(subheading("h-radios", "Radio group"))
            .child(display)
            .child(subheading("h-tabs", "Tabs"))
            .child(div().max_w(px(480.0)).child(tab_list).child(panel))
            .child(subheading("h-select", "Select"))
            .child(row().child(select))
    }

    // ── People ───────────────────────────────────────────────────────────────

    pub(super) fn people(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let labelled = |el: gpui::AnyElement, text: SharedString| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(space::S1))
                .child(el)
                .child(caption(text, c.text_muted))
        };
        let sizes =
            row()
                .gap(px(space::S4))
                .items_end()
                .children(avatar::SIZES.iter().enumerate().map(|(i, &size)| {
                    let (id, name, _) = PEOPLE[i];
                    labelled(
                        avatar(("size", i), id, name, size)
                            .presence(Presence::ALL[i % 4])
                            .into_any_element(),
                        format!("{size:.0}").into(),
                    )
                }));
        let presence = row()
            .gap(px(space::S4))
            .children(Presence::ALL.iter().enumerate().map(|(i, &p)| {
                let (id, name, _) = PEOPLE[i];
                labelled(
                    avatar(("presence", i), id, name, 40.0)
                        .presence(p)
                        .into_any_element(),
                    p.label().into(),
                )
            }));
        let members = list("members", "Members")
            .flex()
            .flex_col()
            .max_w(px(360.0))
            .children(PEOPLE.iter().enumerate().map(|(i, &(id, name, team))| {
                let p = Presence::ALL[i % 4];
                super::item(("member", i), crate::avatar::Avatar::label(name, Some(p)))
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .px(px(space::S2))
                    .py(px(space::S1_5))
                    .rounded(px(radius::MD))
                    .child(
                        avatar(("member-avatar", i), id, name, 32.0)
                            .presence(p)
                            .decorative(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().type_style(&typography::BODY_STRONG).child(name))
                            .child(caption(format!("{team} · {}", p.label()), c.text_muted)),
                    )
            }));
        let unread = row()
            .gap(px(space::S4))
            .child(labelled(
                unread_pill("pill-1", 1, &theme).into_any_element(),
                "1".into(),
            ))
            .child(labelled(
                unread_pill("pill-12", 12, &theme).into_any_element(),
                "12".into(),
            ))
            .child(labelled(
                unread_pill("pill-120", 120, &theme).into_any_element(),
                "120".into(),
            ))
            .child(labelled(
                unread_dot("unread-dot", &theme).into_any_element(),
                "no count".into(),
            ));
        column()
            .child(para(
                "people-intro",
                "Without a picture, an avatar shows initials on a colour picked from the person's ID. Presence is a shape as well as a colour, and screen readers hear it with the name.",
                c.text_muted,
            ))
            .child(subheading("h-avatar-sizes", "Sizes"))
            .child(sizes)
            .child(subheading("h-presence", "Presence"))
            .child(presence)
            .child(subheading("h-members", "In a list"))
            .child(members)
            .child(subheading("h-unread", "Unread"))
            .child(unread)
    }

    // ── Status ───────────────────────────────────────────────────────────────

    pub(super) fn status(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let k = &self.parts;
        let banners = column()
            .gap(px(space::S2))
            .child(
                banner(
                    "banner-offline",
                    Severity::Warning,
                    "You're offline. Messages will send when you reconnect.",
                    &theme,
                )
                .child(
                    button(
                        "banner-retry",
                        "Retry now",
                        ButtonStyle::Ghost,
                        &k.retry,
                        &theme,
                    )
                    .compact()
                    .on_click(cx.listener(|g, _, _, cx| g.acted("Reconnecting…", cx))),
                ),
            )
            .child(banner(
                "banner-update",
                Severity::Info,
                "Kizuna was updated. It will restart when you're idle.",
                &theme,
            ))
            .child(banner(
                "banner-degraded",
                Severity::Danger,
                "Search is unavailable right now. Messages still send.",
                &theme,
            ));
        let bars = column()
            .max_w(px(360.0))
            .child(caption(
                "Uploading design-review.pdf (40 %)",
                c.text_secondary,
            ))
            .child(progress("upload", "Uploading design-review.pdf", Some(0.4)))
            .child(caption("Syncing messages", c.text_secondary))
            .child(progress("sync", "Syncing messages", None));
        let spinners = row()
            .gap(px(space::S4))
            .child(spinner(16.0).label("spinner-small", "Loading channels"))
            .child(spinner(24.0).label("spinner-large", "Loading members"));
        let message = |i: usize, width: f32| {
            div()
                .flex()
                .gap(px(space::S3))
                .child(skeleton().size(px(36.0)).rounded_full())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S2))
                        .pt(px(space::S1))
                        .child(skeleton().w(px(96.0 + 24.0 * i as f32)))
                        .child(skeleton().w(px(width))),
                )
        };
        let skeletons = loading("skeleton-demo", "Loading messages")
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .max_w(px(420.0))
            .child(message(0, 280.0))
            .child(message(1, 220.0))
            .child(message(2, 300.0));
        let empty = empty_state(
            "empty-demo",
            Icon::Inbox,
            "No messages yet",
            "Say hello: everyone in #design will see it.",
            &theme,
        )
        .rounded(px(radius::LG))
        .border_1()
        .border_dashed()
        .border_color(c.border_subtle)
        .max_w(px(480.0))
        .child(
            button(
                "empty-write",
                "Write a message",
                ButtonStyle::Primary,
                &k.write,
                &theme,
            )
            .on_click(cx.listener(|g, _, _, cx| g.acted("Writing a message", cx))),
        );
        let error = error_state(
            "error-demo",
            "Couldn't load pinned messages. Check your connection, then try again.",
            &theme,
        )
        .max_w(px(480.0))
        .child(
            button(
                "error-retry",
                "Try again",
                ButtonStyle::Secondary,
                &k.reload,
                &theme,
            )
            .compact()
            .on_click(cx.listener(|g, _, _, cx| g.acted("Loading pinned messages…", cx))),
        );
        let dividers = column()
            .max_w(px(480.0))
            .child(divider(&theme))
            .child(labelled_divider("divider-today", "Today", &theme))
            .child(labelled_divider("divider-new", "New messages", &theme));
        let acted = k.acted.clone().unwrap_or_else(|| "Nothing yet".into());
        column()
            .child(para(
                "status-intro",
                "Loading never takes over the screen: skeletons stand in for content and shimmer in step (they stand still when the system asks for less motion). Banners and errors say what happened and what to do.",
                c.text_muted,
            ))
            .child(subheading("h-banners", "Banners"))
            .child(banners)
            .child(subheading("h-progress", "Progress"))
            .child(bars)
            .child(subheading("h-spinners", "Spinners"))
            .child(spinners)
            .child(subheading("h-skeletons", "Skeletons"))
            .child(skeletons)
            .child(subheading("h-empty", "Empty state"))
            .child(empty)
            .child(subheading("h-error", "Error state"))
            .child(error)
            .child(subheading("h-dividers", "Dividers"))
            .child(dividers)
            .child(status_line("status-status", acted, &theme))
    }
}
