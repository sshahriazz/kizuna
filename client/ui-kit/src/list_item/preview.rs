//! The Gallery pages of rows: list items of every kind in every state, a sidebar of nav rows
//! (a tree, one Tab stop with the arrows inside) under a collapsible section header, and the
//! section header on its own.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::{
    ChannelKind, ListItem, RowKind, RowRole, SectionHeader, list_item, nav_item, section_header,
};
use crate::button::icon_button;
use crate::button::preview::{row, stops};
use crate::focus::{Axis, keyed, keyed_keys};
use crate::icon::{Icon, IconColor, IconMoment, IconSize};
use crate::motion::MomentPlayer;
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _, Selectable as _};
use crate::{ActiveTheme as _, Theme};

/// The Gallery's page of nav rows (a nav row is a [`ListItem`] of [`RowKind::Nav`]).
pub struct NavItem;

/// A panel of `fill` holding `content`, as wide as the sidebar.
fn panel(fill: gpui::Hsla, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .w(theme.layout.sidebar)
        .p(theme.space.sidebar_inset)
        .rounded(theme.radius.md)
        .bg(fill)
}

/// Live Tab stops in the list item preview.
const ITEM_STOPS: usize = 8;

impl Component for ListItem {
    const NAME: &'static str = "List item";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One row for every list, list box, tree and navigation \
        (docs/04 §9.4), in four kinds: nav, menu, line and tall. A leading icon or avatar, a \
        label and its detail, an end slot (badge, dot, time, row actions); selected and current \
        never look alike.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let mut stops = stops("list-item-preview-focus", ITEM_STOPS, window, cx);
        let mut next = || stops.next().unwrap_or_else(|| cx.focus_handle());
        let line = |id: &str, label: &str| {
            list_item(SharedString::from(id.to_owned()), label.to_owned())
                .icon(Icon::User)
                .on_click(|_, _, _| {})
        };
        let members = div().flex().flex_col().w(t.layout.sidebar).children([
            line("line-ada", "Ada Lovelace")
                .detail("ada")
                .focusable(&next()),
            line("line-grace", "Grace Hopper")
                .detail("grace")
                .unread(true)
                .focusable(&next()),
            line("line-katherine", "Katherine Johnson")
                .time("09:41")
                .focusable(&next()),
        ]);
        let tall = |id: &str, label: &str, about: &str, unread: bool| {
            list_item(SharedString::from(id.to_owned()), label.to_owned())
                .kind(RowKind::Tall)
                .icon(Icon::At)
                .detail(about.to_owned())
                .time("09:41")
                .unread(unread)
                .action(icon_button(
                    format!("{id}-read"),
                    Icon::Check,
                    "Mark as read",
                ))
                .on_click(|_, _, _| {})
        };
        let inbox = div().flex().flex_col().w(t.layout.sidebar).children([
            tall(
                "tall-design",
                "Ada mentioned you in #design",
                "Can you look at the new tokens before the review?",
                true,
            )
            .focusable(&next()),
            tall(
                "tall-launch",
                "Grace replied in launch-plan",
                "Shipping on Thursday works for me.",
                false,
            )
            .focusable(&next()),
            // A search result: the excerpt under the author, its matched words marked.
            list_item("tall-result", "Mei Chen")
                .kind(RowKind::Tall)
                .time("14:05")
                .excerpt(
                    "…the rail spacing feels tight next to the new sidebar…",
                    vec![7..11, 12..19],
                )
                .accessible_name(
                    "Mei Chen, 14:05: …the rail spacing feels tight next to the new sidebar…",
                )
                .on_click(|_, _, _| {})
                .focusable(&next()),
        ]);
        let states = |kind: RowKind| {
            let id = |state: &str| SharedString::from(format!("{}-{state}", kind.name()));
            let make = |state: &str| {
                list_item(id(state), kind.name())
                    .kind(kind)
                    .icon(Icon::Hash)
            };
            let mut items: Vec<ListItem> = Held::ALL
                .iter()
                .map(|held| make(held.name()).held(*held))
                .collect();
            items.push(make("selected").selected(true).held(Held::Hover));
            items.push(make("current").current(true).held(Held::Focus));
            items.push(make("disabled").disabled(true).held(Held::Hover));
            row(
                format!(
                    "{}: hover, pressed, focus; selected, current, disabled",
                    kind.name()
                ),
                items
                    .into_iter()
                    .map(|item| div().w(t.layout.sidebar).child(item)),
                t,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("Menu rows in a list box", [menu(window, cx)], t))
            .child(row("Line rows: members", [members], t))
            .child(row(
                "Tall rows: the inbox, actions on hover; text cut short shows in full in a \
                 tooltip, under the pointer or (the label) with focus",
                [inbox],
                t,
            ))
            .children(RowKind::ALL.map(states))
            .into_any_element()
    }
}

/// A list box of menu rows: one Tab stop, the arrows inside, a selected, a current and a
/// disabled option (still reachable, so it can be read).
fn menu(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let items = [
        (Icon::Check, "Mark as read"),
        (Icon::BellOff, "Mute channel"),
        (Icon::Link, "Copy link"),
        (Icon::Trash, "Delete channel"),
    ];
    let id = ElementId::from("list-item-menu");
    let labels = items
        .iter()
        .map(|&(_, l)| SharedString::new_static(l))
        .collect();
    let list = keyed(&id, labels, true, window, cx);
    let handles: Vec<_> = {
        let list = list.read(cx);
        (0..list.len()).map(|i| list.handle(i)).collect()
    };
    let rows = items
        .into_iter()
        .zip(handles)
        .enumerate()
        .map(|(i, ((glyph, label), focus))| {
            list_item(("menu-row", i), label)
                .kind(RowKind::Menu)
                .role(RowRole::Option)
                .icon(glyph)
                .selected(i == 1)
                .current(i == 2)
                .disabled(i == 3)
                .focusable(&focus)
                .on_click(|_, _, _| {})
        });
    let el = div()
        .id(id)
        .role(Role::ListBox)
        .aria_label("Channel actions")
        .flex()
        .flex_col()
        .w(theme.layout.sidebar)
        .p(theme.space.s1)
        .rounded(theme.radius.md)
        .border(theme.line.edge)
        .border_color(theme.colors.border_subtle)
        .bg(theme.colors.bg_overlay)
        .children(rows);
    keyed_keys(el, Axis::Vertical, &list).into_any_element()
}

/// The sidebar preview's state: the open channel, the section's collapse and its chevron.
struct Sidebar {
    open: usize,
    collapsed: bool,
    chevron: Entity<IconMoment>,
}

impl Sidebar {
    fn new(cx: &mut Context<Self>) -> Self {
        let chevron = cx.new(|_| {
            IconMoment::new(Icon::Chevron, MomentPlayer::new())
                .icon_size(IconSize::Xs)
                .color(IconColor::Muted)
        });
        Self {
            open: CHANNELS.len() - 2,
            collapsed: false,
            chevron,
        }
    }
}

/// A made-up channel: its name, kind, privacy, unread, mentions and muted.
type Channel = (&'static str, ChannelKind, bool, bool, u32, bool);

const CHANNELS: [Channel; 7] = [
    ("general", ChannelKind::Text, false, false, 0, false),
    ("design", ChannelKind::Text, false, true, 0, false),
    ("launch-plan", ChannelKind::Forum, true, true, 2, false),
    ("random", ChannelKind::Text, false, true, 0, true),
    ("announcements", ChannelKind::Text, false, false, 1, true),
    ("engineering", ChannelKind::Text, false, false, 0, false),
    ("leads", ChannelKind::Text, true, false, 0, false),
];

/// The shortcuts above the channels: Inbox (with its count), Threads, Saved.
const SHORTCUTS: [(Icon, &str); 3] = [
    (Icon::Inbox, "Inbox"),
    (Icon::Threads, "Threads"),
    (Icon::Bookmark, "Saved"),
];

impl Component for NavItem {
    const NAME: &'static str = "Nav item";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The sidebar's rows (docs/04 §9.5): shortcuts and \
        channels in a tree under collapsible section headers, one Tab stop with the arrows \
        inside. Unread rows are bolder, mentions show a badge, muted rows are quiet with a \
        crossed bell, and screen readers hear all of it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let state = window.use_keyed_state("nav-item-preview", cx, |_, cx| Sidebar::new(cx));
        let (open, collapsed, chevron) = {
            let s = state.read(cx);
            (s.open, s.collapsed, s.chevron.clone())
        };
        let mut labels: Vec<SharedString> = SHORTCUTS
            .iter()
            .map(|(_, l)| SharedString::new_static(l))
            .collect();
        labels.push(SharedString::new_static("Product"));
        if !collapsed {
            labels.extend(CHANNELS.iter().map(|c| SharedString::new_static(c.0)));
        }
        let id = ElementId::from("nav-item-tree");
        let list = keyed(&id, labels, false, window, cx);
        let handles: Vec<_> = {
            let list = list.read(cx);
            (0..list.len()).map(|i| list.handle(i)).collect()
        };
        let mut handles = handles.into_iter();
        let mut next = || handles.next().unwrap_or_else(|| cx.focus_handle());
        let shortcuts: Vec<ListItem> = SHORTCUTS
            .iter()
            .map(|&(glyph, label)| {
                let row = nav_item(label, label)
                    .role(RowRole::TreeItem)
                    .level(1)
                    .icon(glyph)
                    .focusable(&next())
                    .on_click(|_, _, _| {});
                if glyph == Icon::Inbox {
                    row.count(3)
                } else {
                    row
                }
            })
            .collect();
        let toggle = state.clone();
        let header = section_header("nav-section-product", "Product")
            .tree_item(1)
            .collapsed(collapsed)
            .chevron(chevron)
            .add_button(icon_button(
                "nav-add-product",
                Icon::Plus,
                "Create a channel in Product",
            ))
            .focusable(&next())
            .on_click(move |_, _, cx| {
                toggle.update(cx, |s, cx| {
                    s.collapsed = !s.collapsed;
                    let collapsed = s.collapsed;
                    s.chevron.update(cx, |m, cx| m.set_collapsed(collapsed, cx));
                    cx.notify();
                });
            });
        let channels: Vec<ListItem> = if collapsed {
            Vec::new()
        } else {
            CHANNELS
                .iter()
                .enumerate()
                .map(|(i, &(name, kind, private, unread, mentions, muted))| {
                    let open_it = state.clone();
                    nav_item(name, name)
                        .role(RowRole::TreeItem)
                        .level(2)
                        .channel(kind, private)
                        .unread(unread)
                        .mentions(mentions)
                        .muted(muted)
                        .selected(i == open)
                        .focusable(&next())
                        .on_click(move |_, _, cx| {
                            open_it.update(cx, |s, cx| {
                                s.open = i;
                                cx.notify();
                            });
                        })
                })
                .collect()
        };
        let gap = RowKind::Nav.gap(t);
        let tree = div()
            .id(id)
            .role(Role::Tree)
            .aria_label("Sidebar")
            .flex()
            .flex_col()
            .gap(gap)
            .children(shortcuts)
            .child(header)
            .children(channels);
        let tree = keyed_keys(tree, Axis::Vertical, &list);
        let held = |held: Held| {
            nav_item(SharedString::from(format!("nav-{}", held.name())), "design")
                .icon(Icon::Hash)
                .unread(true)
                .held(held)
        };
        let pictures = panel(t.colors.bg_sidebar, t)
            .gap(gap)
            .children(Held::ALL.map(held))
            .child(
                nav_item("nav-selected-hover", "engineering")
                    .icon(Icon::Hash)
                    .selected(true)
                    .held(Held::Hover),
            )
            .child(
                nav_item("nav-disabled", "archived")
                    .icon(Icon::Hash)
                    .disabled(true)
                    .held(Held::Hover),
            )
            .child(
                nav_item("nav-dimmed", "Alan (offline)")
                    .icon(Icon::User)
                    .dimmed(true)
                    .held(Held::Focus),
            );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row(
                "The sidebar: one Tab stop, ↑ ↓ inside",
                [panel(t.colors.bg_sidebar, t).child(tree)],
                t,
            ))
            .child(row(
                "Hover, pressed, focus; selected under the pointer, disabled, dimmed",
                [pictures],
                t,
            ))
            .into_any_element()
    }
}

/// Live Tab stops in the section header preview.
const HEADER_STOPS: usize = 2;

impl Component for SectionHeader {
    const NAME: &'static str = "Section header";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A collapsible category of the sidebar (docs/04 §9.4): \
        a quiet caption with a chevron that turns while collapsed and an add button shown on \
        hover and focus. A button with an expanded state; its target reaches into the space \
        around it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let mut stops = stops("section-header-preview-focus", HEADER_STOPS, window, cx);
        let collapsed = window.use_keyed_state("section-header-preview", cx, |_, _| false);
        let shut = *collapsed.read(cx);
        let toggle = collapsed.clone();
        let mut next = || stops.next().unwrap_or_else(|| cx.focus_handle());
        let live = section_header("header-live", "Product")
            .collapsed(shut)
            .add_button(icon_button(
                "header-live-add",
                Icon::Plus,
                "Create a channel in Product",
            ))
            .focusable(&next())
            .on_click(move |_, _, cx| {
                toggle.update(cx, |shut, cx| {
                    *shut = !*shut;
                    cx.notify();
                });
            });
        let plain = section_header("header-plain", "Direct messages")
            .collapsed(true)
            .focusable(&next())
            .on_click(|_, _, _| {});
        let pictures = Held::ALL.map(|held| {
            section_header(
                SharedString::from(format!("header-{}", held.name())),
                "Product",
            )
            .held(held)
        });
        let sidebar = |content: Vec<AnyElement>| panel(t.colors.bg_sidebar, t).children(content);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row(
                "Expanded with an add button, and collapsed",
                [sidebar(vec![
                    live.into_any_element(),
                    plain.into_any_element(),
                ])],
                t,
            ))
            .child(row(
                "Hover, pressed, focus; disabled",
                [sidebar(
                    pictures
                        .into_iter()
                        .map(IntoElement::into_any_element)
                        .chain([section_header("header-disabled", "Archive")
                            .disabled(true)
                            .held(Held::Hover)
                            .into_any_element()])
                        .collect(),
                )],
                t,
            ))
            .into_any_element()
    }
}
