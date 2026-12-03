//! The sidebar: the workspace's menu, search, then one tree of everything
//! to open — Threads / Inbox / Saved, categories of channels (which
//! collapse) and direct messages.
//!
//! The tree is one tab stop. ↑ ↓ Home End move; ← collapses a category (or
//! goes up to it), → opens it (or goes into it); typing jumps; Enter or a
//! click opens the row. Channels show unread (bold), mentions (a count),
//! muted (dimmed, a bell) and private (a lock); messages show presence.

use gpui::{
    Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self, ChannelKind};
use kizuna_ui_kit::avatar;
use kizuna_ui_kit::focus::{self, ROVING, typed_letter};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::Kind;
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{
    FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, Theme, TypographyExt, shortcuts,
    typography,
};

use super::rail::badge;
use super::{Route, ShellView};

/// The views above the channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Shortcut {
    Threads,
    Inbox,
    Saved,
}

impl Shortcut {
    const ALL: [Self; 3] = [Self::Threads, Self::Inbox, Self::Saved];

    fn label(self) -> &'static str {
        match self {
            Self::Threads => "Threads",
            Self::Inbox => "Inbox",
            Self::Saved => "Saved",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Threads => Icon::MessagesSquare,
            Self::Inbox => Icon::Inbox,
            Self::Saved => Icon::Bookmark,
        }
    }

    fn route(self) -> Route {
        match self {
            Self::Threads => Route::Threads,
            Self::Inbox => Route::Inbox,
            Self::Saved => Route::Saved,
        }
    }
}

/// A row of the sidebar's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Row {
    Shortcut(Shortcut),
    /// A category (index into `mock::CATEGORIES`).
    Category(usize),
    Channel(&'static str),
    /// "Direct messages", which collapses like a category.
    DmHeader,
    Dm(&'static str),
}

impl Row {
    /// What it's called: the type-ahead text.
    fn label(self) -> String {
        match self {
            Self::Shortcut(s) => s.label().to_owned(),
            Self::Category(i) => mock::CATEGORIES[i].name.to_owned(),
            Self::Channel(id) => mock::channel_by_id(id).name.to_owned(),
            Self::DmHeader => "Direct messages".to_owned(),
            Self::Dm(id) => mock::dm_title(dm(id)),
        }
    }

    /// Its name for tests: `"channel:design"`.
    fn test_name(self) -> String {
        let kind = match self {
            Self::Shortcut(_) => "shortcut",
            Self::Category(_) | Self::DmHeader => "category",
            Self::Channel(_) => "channel",
            Self::Dm(_) => "dm",
        };
        format!("{kind}:{}", self.label())
    }

    /// The group it sits in.
    fn parent(self) -> Option<Self> {
        match self {
            Self::Channel(id) => mock::CATEGORIES
                .iter()
                .position(|c| c.channels.iter().any(|ch| ch.id == id))
                .map(Self::Category),
            Self::Dm(_) => Some(Self::DmHeader),
            _ => None,
        }
    }

    fn is_group(self) -> bool {
        matches!(self, Self::Category(_) | Self::DmHeader)
    }

    fn children(self) -> Vec<Self> {
        match self {
            Self::Category(i) => mock::CATEGORIES[i]
                .channels
                .iter()
                .map(|c| Self::Channel(c.id))
                .collect(),
            Self::DmHeader => mock::dms().iter().map(|d| Self::Dm(d.id)).collect(),
            _ => Vec::new(),
        }
    }

    fn element_id(self) -> ElementId {
        ElementId::Name(self.test_name().into())
    }
}

fn dm(id: &str) -> &'static mock::Dm {
    mock::dm_by_id(id)
}

/// Every row, as if nothing were collapsed.
pub(super) fn all_rows() -> Vec<Row> {
    let mut rows: Vec<Row> = Shortcut::ALL.iter().map(|&s| Row::Shortcut(s)).collect();
    for i in 0..mock::CATEGORIES.len() {
        rows.push(Row::Category(i));
        rows.extend(Row::Category(i).children());
    }
    rows.push(Row::DmHeader);
    rows.extend(Row::DmHeader.children());
    rows
}

/// The row that opens `route`.
pub(super) fn row_of(route: Route) -> Option<Row> {
    Some(match route {
        Route::Channel(id) => Row::Channel(id),
        Route::Dm(id) => Row::Dm(id),
        Route::Threads => Row::Shortcut(Shortcut::Threads),
        Route::Inbox => Row::Shortcut(Shortcut::Inbox),
        Route::Saved => Row::Shortcut(Shortcut::Saved),
        Route::DirectMessages => Row::DmHeader,
    })
}

/// What the workspace menu offers.
fn workspace_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::new("invite", "Invite people").glyph("+"),
        MenuItem::new("create-channel", "Create channel").group("Make"),
        MenuItem::new("create-category", "Create category").group("Make"),
        MenuItem::new("workspace-settings", "Workspace settings").group("Settings"),
        MenuItem::new("notification-settings", "Notification settings").group("Settings"),
        MenuItem::new("leave", "Leave workspace").danger(),
    ]
}

impl ShellView {
    /// The rows shown (collapsed groups hide their children).
    pub(super) fn visible_rows(&self) -> Vec<Row> {
        all_rows()
            .into_iter()
            .filter(|row| row.parent().is_none_or(|p| !self.collapsed.contains(&p)))
            .collect()
    }

    fn row_focus(&self, row: Row) -> FocusHandle {
        self.rows[&row].clone().tab_stop(row == self.active_row)
    }

    /// Follows focus moved by a click: call at the start of render.
    pub(super) fn sync_rows(&mut self, window: &Window) {
        if let Some((&row, _)) = self.rows.iter().find(|(_, h)| h.is_focused(window)) {
            self.active_row = row;
        }
    }

    fn focus_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        self.active_row = row;
        window.focus(&self.rows[&row], cx);
        cx.notify();
    }

    /// Moves `by` rows (clamped), or to the first / last.
    fn step_row(&mut self, to: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_rows(window);
        let rows = self.visible_rows();
        let at = rows.iter().position(|r| *r == self.active_row).unwrap_or(0);
        let next = match to {
            Step::By(by) => at.saturating_add_signed(by).min(rows.len() - 1),
            Step::First => 0,
            Step::Last => rows.len() - 1,
        };
        self.type_ahead.reset();
        self.focus_row(rows[next], window, cx);
    }

    /// ←: collapses an open group, or goes up to the row's group.
    fn tree_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_rows(window);
        let row = self.active_row;
        if row.is_group() && !self.collapsed.contains(&row) {
            self.collapsed.insert(row);
            cx.notify();
        } else if let Some(parent) = row.parent() {
            self.focus_row(parent, window, cx);
        }
    }

    /// →: opens a collapsed group, or goes into an open one.
    fn tree_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_rows(window);
        let row = self.active_row;
        if !row.is_group() {
            return;
        }
        if self.collapsed.remove(&row) {
            cx.notify();
        } else if let Some(&first) = row.children().first() {
            self.focus_row(first, window, cx);
        }
    }

    fn type_ahead_row(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(typed) = typed_letter(event) else {
            return;
        };
        self.sync_rows(window);
        let rows = self.visible_rows();
        let labels: Vec<String> = rows.iter().map(|r| r.label()).collect();
        let at = rows.iter().position(|r| *r == self.active_row).unwrap_or(0);
        if let Some(i) = self
            .type_ahead
            .find(typed, std::time::Instant::now(), &labels, at)
        {
            self.focus_row(rows[i], window, cx);
            cx.stop_propagation();
        }
    }

    /// Enter or a click: open the row, or collapse / open a group.
    fn activate_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        self.active_row = row;
        match row {
            Row::Category(_) | Row::DmHeader => {
                if !self.collapsed.remove(&row) {
                    self.collapsed.insert(row);
                }
                cx.notify();
            }
            Row::Shortcut(s) => self.open(s.route(), cx),
            Row::Channel(id) => self.open(Route::Channel(id), cx),
            Row::Dm(id) => self.open(Route::Dm(id), cx),
        }
        // On a compact window the sidebar was over the main pane: done.
        if self.sidebar_peek && !row.is_group() {
            self.sidebar_peek = false;
            self.regions.focus(super::MESSAGES, window, cx);
        }
    }

    pub(super) fn sidebar(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // F6 into the sidebar lands on the open row, not the menu above it.
        let entry = self.rows[&self.active_row].clone();
        self.regions.set_entry(super::SIDEBAR, &entry);
        let c = theme.colors;
        let workspace = self
            .workspaces
            .iter()
            .find(|w| w.id == self.workspace)
            .map_or_else(|| "Workspace".into(), |w| w.name.clone());
        focus::name(&self.header_button, format!("button:{workspace}"), cx);
        focus::name(&self.search_button, "button:Search", cx);
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(layout::HEADER))
            .px(px(space::S2))
            .border_b_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("workspace-menu")
                    .track_focus(&self.header_button)
                    .role(Role::Button)
                    .aria_label(format!("{workspace}: workspace menu"))
                    .aria_expanded(self.header_menu.is_open())
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .h(px(36.0))
                    .px(px(space::S2))
                    .rounded(px(radius::MD))
                    .type_style(&typography::TITLE_3)
                    .cursor_pointer()
                    .hover(move |s| s.bg(c.bg_hover))
                    .focus_glow(theme)
                    .on_click(cx.listener(|view, _, window, cx| view.open_header_menu(window, cx)))
                    .child(div().flex_1().min_w_0().truncate().child(workspace))
                    .child(icon::icon(Icon::ChevronDown, c.text_secondary))
                    .child(self.header_at.track()),
            );
        let search_keys = shortcuts::display(cx, "overlays.quick-switcher");
        let search_aria = shortcuts::aria_keys(cx, "overlays.quick-switcher");
        let search = div()
            .id("search-trigger")
            .track_focus(&self.search_button)
            .role(Role::Button)
            .aria_label("Search")
            .when_some(search_aria, |d, k| d.aria_keyshortcuts(k))
            .mx(px(space::S2))
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(32.0))
            .px(px(space::S2))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_app)
            .type_style(&typography::SMALL)
            .text_color(c.text_muted)
            .cursor_pointer()
            .hover(move |s| s.border_color(c.border_strong))
            .focus_glow_on(theme, c.bg_app)
            .on_click(cx.listener(|view, _, window, cx| view.open_search(window, cx)))
            .child(icon::icon(Icon::Search, c.text_muted))
            .child(div().flex_1().child("Search"))
            .children(search_keys.map(|k| {
                div()
                    .px(px(space::S1))
                    .rounded(px(radius::SM))
                    .bg(c.bg_hover)
                    .type_style(&typography::CAPTION)
                    .child(k)
            }));
        let tree = div()
            .id("sidebar-tree")
            .key_context(ROVING)
            .role(Role::Tree)
            .aria_label("Channels and direct messages")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .px(px(space::S2))
            .pb(px(space::S3))
            .on_action(cx.listener(|v, _: &SelectNext, w, cx| v.step_row(Step::By(1), w, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, w, cx| v.step_row(Step::By(-1), w, cx)))
            .on_action(cx.listener(|v, _: &SelectFirst, w, cx| v.step_row(Step::First, w, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, w, cx| v.step_row(Step::Last, w, cx)))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                let m = &event.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.shift {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "left" => {
                        view.tree_left(window, cx);
                        cx.stop_propagation();
                    }
                    "right" => {
                        view.tree_right(window, cx);
                        cx.stop_propagation();
                    }
                    _ => view.type_ahead_row(event, window, cx),
                }
            }))
            .children(
                self.visible_rows()
                    .into_iter()
                    .map(|row| self.row(row, theme, cx).into_any_element()),
            );
        div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .track_focus(self.regions.container(super::SIDEBAR))
            .role(Role::Navigation)
            .aria_label("Sidebar")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .bg(c.bg_sidebar)
            .child(header)
            .child(search)
            .child(tree)
    }

    fn row(&self, row: Row, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let handle = self.row_focus(row);
        focus::name(&handle, row.test_name(), cx);
        let selected = super::sidebar::row_of(self.route) == Some(row);
        let base = div()
            .id(row.element_id())
            .track_focus(&handle)
            .role(Role::TreeItem)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(space::S2))
            .h(px(30.0))
            .px(px(space::S2))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .when(selected, |d| d.bg(c.bg_selected))
            .hover(move |s| s.bg(if selected { c.bg_selected } else { c.bg_hover }))
            .focus_glow_on(theme, if selected { c.bg_selected } else { c.bg_hover })
            .on_click(cx.listener(move |view, _, window, cx| view.activate_row(row, window, cx)));
        match row {
            Row::Shortcut(s) => {
                let count = if s == Shortcut::Inbox {
                    self.inbox_unread
                } else {
                    0
                };
                let label = if count > 0 {
                    format!("{}, {count} unread", s.label())
                } else {
                    s.label().to_owned()
                };
                base.aria_label(label)
                    .aria_level(1)
                    .aria_selected(selected)
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(icon::icon(s.icon(), c.text_muted))
                    .child(div().flex_1().child(s.label()))
                    .when(count > 0, |d| d.child(badge(count, theme)))
            }
            Row::Category(_) | Row::DmHeader => {
                let open = !self.collapsed.contains(&row);
                base.aria_label(row.label())
                    .aria_level(1)
                    .aria_expanded(open)
                    .mt(px(space::S2))
                    .h(px(26.0))
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_muted)
                    .child(icon::icon(
                        if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        c.text_muted,
                    ))
                    .child(row.label().to_uppercase())
            }
            Row::Channel(id) => {
                let ch = mock::channel_by_id(id);
                let mut states = Vec::new();
                if ch.private {
                    states.push("private".to_owned());
                }
                match ch.kind {
                    ChannelKind::Forum => states.push("forum".into()),
                    ChannelKind::Announcement => states.push("announcements".into()),
                    ChannelKind::Text => {}
                }
                if ch.muted {
                    states.push("muted".into());
                }
                match ch.mentions {
                    0 if ch.unread => states.push("unread".into()),
                    0 => {}
                    1 => states.push("1 mention".into()),
                    n => states.push(format!("{n} mentions")),
                }
                let label = std::iter::once(format!("# {}", ch.name))
                    .chain(states)
                    .collect::<Vec<_>>()
                    .join(", ");
                let glyph = if ch.private {
                    Icon::Lock
                } else if ch.kind == ChannelKind::Forum {
                    Icon::MessagesSquare
                } else if ch.kind == ChannelKind::Announcement {
                    Icon::Bell
                } else {
                    Icon::Hash
                };
                let bright = (ch.unread || ch.mentions > 0) && !ch.muted;
                base.aria_label(label)
                    .aria_level(2)
                    .aria_selected(selected)
                    .type_style(if bright {
                        &typography::BODY_STRONG
                    } else {
                        &typography::SMALL
                    })
                    .text_color(if selected || bright {
                        c.text_primary
                    } else if ch.muted {
                        c.text_muted
                    } else {
                        c.text_secondary
                    })
                    .child(icon::icon(glyph, c.text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(ch.name))
                    .when(ch.muted, |d| {
                        d.child(icon::icon(Icon::BellOff, c.text_muted))
                    })
                    .when(ch.mentions > 0, |d| d.child(badge(ch.mentions, theme)))
            }
            Row::Dm(id) => {
                let dm = dm(id);
                let title = mock::dm_title(dm);
                let face = match dm.with {
                    [one] => {
                        let p = mock::person_by_id(one);
                        let presence = super::presence(p.presence);
                        (
                            avatar::avatar(
                                ElementId::Name(format!("dm-avatar-{id}").into()),
                                p.id,
                                p.name,
                                20.0,
                            )
                            .presence(presence)
                            .on_surface(c.bg_sidebar)
                            .decorative()
                            .into_any_element(),
                            Some(presence.label()),
                        )
                    }
                    group => (
                        div()
                            .size(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(c.bg_hover)
                            .type_style(&typography::MICRO)
                            .child(format!("{}", group.len() + 1))
                            .into_any_element(),
                        None,
                    ),
                };
                let (face, presence) = face;
                let mut label = title.clone();
                if let Some(p) = presence {
                    label.push_str(&format!(", {p}"));
                } else {
                    label.push_str(&format!(", group of {}", dm.with.len() + 1));
                }
                if dm.unread > 0 {
                    label.push_str(&format!(", {} unread", dm.unread));
                }
                base.aria_label(label)
                    .aria_level(2)
                    .aria_selected(selected)
                    .type_style(if dm.unread > 0 {
                        &typography::BODY_STRONG
                    } else {
                        &typography::SMALL
                    })
                    .text_color(if selected || dm.unread > 0 {
                        c.text_primary
                    } else {
                        c.text_secondary
                    })
                    .child(face)
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .when(dm.unread > 0, |d| d.child(badge(dm.unread, theme)))
            }
        }
    }

    /// The workspace's menu, below its name.
    pub fn open_header_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.header_at.get();
        let menu = self.header_menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.header_menu,
            move |window, cx| {
                ContextMenu::below("Workspace", workspace_menu(), trigger, window, cx)
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |view, _, event: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = event;
            view.header_menu.close(window, cx);
            view.workspace_action(id, window, cx);
        });
        self.header_menu.keep(picked);
    }

    /// What a workspace menu item does.
    pub(super) fn workspace_action(
        &mut self,
        id: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match id.as_ref() {
            "invite" => self.open_invite(window, cx),
            "create-channel" => {
                self.open_create(kizuna_feature_overlays::CreateKind::Channel, window, cx);
            }
            "create-category" => {
                self.open_create(kizuna_feature_overlays::CreateKind::Category, window, cx);
            }
            "workspace-settings" => self.open_workspace_settings(None, window, cx),
            "notification-settings" => {
                self.open_settings(Some("settings.notifications"), window, cx);
            }
            "leave" => {
                if let Some(id) = self.workspace_id() {
                    self.confirm(
                        kizuna_feature_overlays::Confirm::LeaveWorkspace(id),
                        window,
                        cx,
                    );
                }
            }
            _ => log::info!("workspace menu: {id}"),
        }
    }

    /// The search trigger: the quick switcher.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_switcher(window, cx);
    }
}

#[derive(Clone, Copy)]
enum Step {
    By(isize),
    First,
    Last,
}
