//! A real workspace's channels (slice 5.1), from the session's channel
//! store ([`kizuna_session::Session::channels`]); nothing here is made up.
//!
//! - **Fetching:** a real workspace's channels are fetched when it shows
//!   and they aren't loaded or on their way. While they load the sidebar
//!   says so; if they fail, it says so (announced) with **Retry**. The
//!   session fetches them again on every reconnect.
//! - **Team** (Slack-shaped): one "Channels" list, A–Z, with a **+**
//!   (Create channel) by its heading when the person may create channels.
//! - **Community** (Discord-shaped): the uncategorised channels, then each
//!   category in order. A category collapses (Enter, Space, a click or ←)
//!   and is heard expanded or collapsed; collapsing is the person's own and
//!   kept only while the app runs (syncing it is slice 3.6). Each category
//!   has a **+** that creates a channel in it, when the person may.
//! - **Rows:** `# name`; one the person can't post in is heard "read only".
//!   The list is one tab stop: ↑ ↓ Home End move, ← → collapse and expand,
//!   typing jumps, Enter opens.
//! - **The open channel:** the workspace's #general at first; then the one
//!   last opened (per workspace, while the app runs). A channel this
//!   session creates opens; one made elsewhere just appears. Opening one
//!   (Enter or a click) goes on into its composer when the person may post
//!   there. The open channel is subscribed to, so its messages arrive
//!   live (slice 6.1).
//! - **Main area:** the channel's header (name, topic, how many members can
//!   see it, as the server counts), its messages ([`super::server_messages`])
//!   or, while there are none, "No messages yet" with **Invite people**;
//!   then the composer, or that the person can't post here.
//! - **F6** goes through the sidebar (the channel list, landing on its open
//!   row), the messages (the list) and the composer, as in a sample
//!   workspace.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use kizuna_feature_overlays::CreateKind;
use kizuna_session::{Channel, Workspace, WorkspaceChannels, WorkspaceKind};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::focus::{self, ROVING, TypeAhead, typed_letter};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::list_item::{Density, list_item, row_heading};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::status::{empty_state, skeleton};
use kizuna_ui_kit::text::{self, Emphasis};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{SelectFirst, SelectLast, SelectNext, SelectPrev, Theme};

use super::server_messages::Shown;
use super::sidebar::{Step, lead};
use super::{COMPOSER, MESSAGES, SIDEBAR, ShellView};

/// Said of a create action the person isn't allowed (the workspace menu).
pub(super) const NEEDS_PERMISSION: &str = "Needs permission";

/// A row of a real workspace's channel list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum ServerRow {
    /// A category, by id.
    Category(String),
    /// A channel, by id.
    Channel(String),
}

/// A real workspace's panes, laid out by `ShellView::panes`.
pub(super) struct ServerParts {
    pub sidebar: AnyElement,
    pub main: AnyElement,
    /// The open channel, if any.
    pub channel: Option<Channel>,
}

/// What the shell keeps about real workspaces' channel lists (in memory).
#[derive(Default)]
pub(super) struct ServerChannels {
    /// The open channel's id, per workspace id.
    open: HashMap<String, String>,
    /// Collapsed categories, by id (ids are unique across workspaces).
    collapsed: HashSet<String>,
    /// Each row's focus, made as rows first show.
    rows: HashMap<ServerRow, FocusHandle>,
    /// The list's tab stop.
    active: Option<ServerRow>,
    type_ahead: TypeAhead,
    /// The **+** buttons: by category id; the team's heading under "".
    create: HashMap<String, FocusHandle>,
}

/// What the person may create in the open real workspace, as its menu
/// shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rights {
    /// The server has said.
    Known { channels: bool, categories: bool },
    /// The channels are still loading.
    Loading,
    /// They didn't load.
    Unavailable,
}

impl Rights {
    pub(super) fn channels(self) -> bool {
        matches!(self, Self::Known { channels: true, .. })
    }

    pub(super) fn categories(self) -> bool {
        matches!(
            self,
            Self::Known {
                categories: true,
                ..
            }
        )
    }

    /// Why a create item is unavailable (`allowed` false).
    pub(super) fn why_not(self) -> &'static str {
        match self {
            Self::Known { .. } => NEEDS_PERMISSION,
            Self::Loading => "Loading…",
            Self::Unavailable => "Unavailable",
        }
    }
}

/// One row as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    row: ServerRow,
    /// The tree level: 1, or 2 inside a category.
    level: usize,
    /// The channel's or category's name (type-ahead).
    name: String,
    /// The category a channel sits in.
    parent: Option<ServerRow>,
}

/// The rows shown: a team's channels A–Z; a community's uncategorised
/// channels, then each category with its channels (unless collapsed).
fn lines(kind: WorkspaceKind, list: &WorkspaceChannels, collapsed: &HashSet<String>) -> Vec<Line> {
    let channel = |c: &Channel, parent: Option<&str>| Line {
        row: ServerRow::Channel(c.id.clone()),
        level: if parent.is_some() { 2 } else { 1 },
        name: c.name.clone(),
        parent: parent.map(|p| ServerRow::Category(p.to_owned())),
    };
    match kind {
        WorkspaceKind::Team => {
            let mut all: Vec<&Channel> = list.channels.iter().collect();
            all.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
            all.into_iter().map(|c| channel(c, None)).collect()
        }
        WorkspaceKind::Community => {
            let mut out = Vec::new();
            for (category, inside) in list.sections() {
                match category {
                    None => out.extend(inside.into_iter().map(|c| channel(c, None))),
                    Some(category) => {
                        out.push(Line {
                            row: ServerRow::Category(category.id.clone()),
                            level: 1,
                            name: category.name.clone(),
                            parent: None,
                        });
                        if !collapsed.contains(&category.id) {
                            out.extend(inside.into_iter().map(|c| channel(c, Some(&category.id))));
                        }
                    }
                }
            }
            out
        }
    }
}

/// Which rows stand out: the open channel's, and the one with the tab
/// stop.
#[derive(Clone, Copy)]
struct Marks<'a> {
    open: Option<&'a ServerRow>,
    active: Option<&'a ServerRow>,
}

/// "1 member", "3 members".
pub(super) fn members(n: u32) -> String {
    if n == 1 {
        "1 member".to_owned()
    } else {
        format!("{n} members")
    }
}

/// A channel row's spoken name: "# rules, read only".
fn channel_label(c: &Channel) -> String {
    if c.can_post {
        format!("# {}", c.name)
    } else {
        format!("# {}, read only", c.name)
    }
}

/// The store's word on one workspace.
struct Store {
    list: Option<WorkspaceChannels>,
    fetching: bool,
    failed: bool,
}

impl Store {
    fn of(workspace: &str, cx: &App) -> Self {
        let Some(session) = kizuna_session::session(cx) else {
            return Self {
                list: None,
                fetching: false,
                failed: false,
            };
        };
        let store = session.read(cx).channels();
        Self {
            list: store.get(workspace).cloned(),
            fetching: store.fetching(workspace),
            failed: store.error(workspace).is_some(),
        }
    }
}

/// Asks the session for `workspace`'s channels (opening it, or Retry).
fn fetch(workspace: String, cx: &mut App) {
    if let Some(session) = kizuna_session::session(cx) {
        session.update(cx, |s, cx| s.fetch_channels(workspace, cx));
    }
}

impl ShellView {
    /// The channel open in `workspace`: the one last opened, else its
    /// default channel (#general), else the first.
    pub(super) fn open_channel<'a>(
        &self,
        workspace: &Workspace,
        list: &'a WorkspaceChannels,
    ) -> Option<&'a Channel> {
        self.server
            .open
            .get(&workspace.id)
            .and_then(|id| list.channel(id))
            .or_else(|| {
                workspace
                    .default_channel
                    .as_ref()
                    .and_then(|d| list.channel(&d.id))
            })
            .or_else(|| list.channel_named(kizuna_session::channels::GENERAL))
            .or_else(|| list.channels.first())
    }

    /// What the open real workspace's menu may offer; `None` for a made-up
    /// workspace.
    pub(super) fn server_rights(&self, cx: &App) -> Option<Rights> {
        let workspace = self.server_workspace(cx)?;
        let store = Store::of(&workspace.id, cx);
        Some(match &store.list {
            Some(list) => Rights::Known {
                channels: list.may_create_channels,
                categories: list.may_create_categories,
            },
            None if store.failed && !store.fetching => Rights::Unavailable,
            None => Rights::Loading,
        })
    }

    /// A channel this session made: it opens (in its workspace).
    pub(super) fn channel_made(&mut self, channel: &Channel, cx: &mut Context<Self>) {
        self.server
            .open
            .insert(channel.workspace_id.clone(), channel.id.clone());
        if self.workspace.as_ref() == channel.workspace_id {
            self.server.active = Some(ServerRow::Channel(channel.id.clone()));
        }
        cx.notify();
    }

    /// Follows focus moved by a click: call at the start of render.
    pub(super) fn sync_server_rows(&mut self, window: &Window) {
        if let Some((row, _)) = self.server.rows.iter().find(|(_, h)| h.is_focused(window)) {
            self.server.active = Some(row.clone());
        }
    }

    /// The open real workspace's rows and the row with the tab stop.
    fn server_lines(&self, cx: &App) -> Option<(Vec<Line>, usize)> {
        let workspace = self.server_workspace(cx)?;
        let list = Store::of(&workspace.id, cx).list?;
        let lines = lines(workspace.kind, &list, &self.server.collapsed);
        let at = self
            .server
            .active
            .as_ref()
            .and_then(|a| lines.iter().position(|l| &l.row == a))
            .unwrap_or(0);
        (!lines.is_empty()).then_some((lines, at))
    }

    fn focus_server_row(&mut self, row: ServerRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.server.rows.get(&row) {
            window.focus(handle, cx);
        }
        self.server.active = Some(row);
        cx.notify();
    }

    fn server_step(&mut self, to: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_server_rows(window);
        let Some((lines, at)) = self.server_lines(cx) else {
            return;
        };
        let next = match to {
            Step::By(by) => at.saturating_add_signed(by).min(lines.len() - 1),
            Step::First => 0,
            Step::Last => lines.len() - 1,
        };
        self.server.type_ahead.reset();
        self.focus_server_row(lines[next].row.clone(), window, cx);
    }

    /// ←: collapses an open category, or goes up to a channel's category.
    fn server_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_server_rows(window);
        let Some((lines, at)) = self.server_lines(cx) else {
            return;
        };
        match &lines[at].row {
            ServerRow::Category(id) if !self.server.collapsed.contains(id) => {
                self.server.collapsed.insert(id.clone());
                cx.notify();
            }
            _ => {
                if let Some(parent) = lines[at].parent.clone() {
                    self.focus_server_row(parent, window, cx);
                }
            }
        }
    }

    /// →: opens a collapsed category, or goes into an open one.
    fn server_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_server_rows(window);
        let Some((lines, at)) = self.server_lines(cx) else {
            return;
        };
        let ServerRow::Category(id) = &lines[at].row else {
            return;
        };
        if self.server.collapsed.remove(id) {
            cx.notify();
        } else if let Some(first) = lines
            .get(at + 1)
            .filter(|l| l.parent.as_ref() == Some(&lines[at].row))
        {
            self.focus_server_row(first.row.clone(), window, cx);
        }
    }

    fn server_type_ahead(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(typed) = typed_letter(event) else {
            return;
        };
        self.sync_server_rows(window);
        let Some((lines, at)) = self.server_lines(cx) else {
            return;
        };
        let names: Vec<&str> = lines.iter().map(|l| l.name.as_str()).collect();
        if let Some(i) = self
            .server
            .type_ahead
            .find(typed, Instant::now(), &names, at)
        {
            self.focus_server_row(lines[i].row.clone(), window, cx);
            cx.stop_propagation();
        }
    }

    /// Enter, Space or a click: open the channel (on into its composer,
    /// when the person may post there), or fold the category.
    fn activate_server_row(&mut self, row: ServerRow, cx: &mut Context<Self>) {
        match &row {
            ServerRow::Category(id) => {
                if !self.server.collapsed.remove(id) {
                    self.server.collapsed.insert(id.clone());
                }
            }
            ServerRow::Channel(id) => {
                self.server
                    .open
                    .insert(self.workspace.to_string(), id.clone());
                let channel = self
                    .server_workspace(cx)
                    .and_then(|w| Store::of(&w.id, cx).list)
                    .and_then(|l| l.channel(id).cloned());
                if let Some(channel) = channel.filter(|c| c.can_post) {
                    self.focus_after_render = Some(self.server_composer_focus(&channel, cx));
                }
            }
        }
        self.server.active = Some(row);
        cx.notify();
    }

    /// A real workspace in place of the sidebar, main pane and right panel
    /// (the Messages region, so F6 reaches it): its channels and the open
    /// one.
    /// A real workspace's sidebar and main pane, for the shell to lay out
    /// as it lays out a sample's (resizable, collapsible, over the main
    /// pane in a narrow window), and the open channel (for its details).
    pub(super) fn render_server_workspace(
        &mut self,
        workspace: &Workspace,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> ServerParts {
        let c = theme.colors;
        let store = Store::of(&workspace.id, cx);
        if store.list.is_none() && !store.fetching && !store.failed {
            let id = workspace.id.clone();
            cx.defer(move |cx| fetch(id, cx));
        }
        let lines = store
            .list
            .as_ref()
            .map(|l| lines(workspace.kind, l, &self.server.collapsed))
            .unwrap_or_default();
        let open = store
            .list
            .as_ref()
            .and_then(|l| self.open_channel(workspace, l))
            .cloned();
        // The open channel's messages arrive live.
        if let Some(open) = &open
            && let Some(session) = kizuna_session::session(cx)
            && session.read(cx).messages().open() != Some(open.id.as_str())
        {
            let id = open.id.clone();
            cx.defer(move |cx| session.update(cx, |s, cx| s.open_channel(id, cx)));
        }
        let open_row = open.as_ref().map(|c| ServerRow::Channel(c.id.clone()));
        let active = self
            .server
            .active
            .clone()
            .filter(|a| lines.iter().any(|l| &l.row == a))
            .or_else(|| {
                open_row
                    .clone()
                    .filter(|o| lines.iter().any(|l| &l.row == o))
            })
            .or_else(|| lines.first().map(|l| l.row.clone()));
        self.server.active.clone_from(&active);
        for line in &lines {
            self.server
                .rows
                .entry(line.row.clone())
                .or_insert_with(|| cx.focus_handle());
        }
        let entry = active
            .as_ref()
            .and_then(|a| self.server.rows.get(a))
            .cloned()
            .unwrap_or_else(|| self.header_button.clone());
        self.regions.set_entry(SIDEBAR, &entry);

        let list_area: AnyElement = match &store.list {
            Some(list) => self
                .server_tree(
                    workspace,
                    list,
                    Marks {
                        open: open_row.as_ref(),
                        active: active.as_ref(),
                    },
                    &lines,
                    theme,
                    cx,
                )
                .into_any_element(),
            None if store.failed && !store.fetching => {
                let id = workspace.id.clone();
                let me = cx.weak_entity();
                screen::frame("server.channels", "channels", cx)
                    .state(ScreenState::Error)
                    .on_retry(move |_, cx| {
                        fetch(id.clone(), cx);
                        // Loading again: say so.
                        let _ = me.update(cx, |_, cx| cx.notify());
                    })
                    .flex_1()
                    .into_any_element()
            }
            None => screen::frame("server.channels", "channels", cx)
                .state(ScreenState::Loading)
                .skeleton(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S3))
                        .p(px(space::S3))
                        .children(
                            [120.0, 96.0, 140.0, 80.0]
                                .map(|w| skeleton().w(px(w)).h(px(12.0)).rounded(px(radius::SM))),
                        ),
                )
                .flex_1()
                .into_any_element(),
        };
        let sidebar = div()
            .id("server-sidebar")
            .debug_selector(|| "server-sidebar".into())
            .track_focus(self.regions.container(SIDEBAR))
            .role(Role::Navigation)
            .aria_label(format!("{}: channels", workspace.name))
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_sidebar)
            .border_r_1()
            .border_color(c.border_subtle)
            .child(
                // The workspace menu, as in a sample's sidebar: Invite
                // people, Create channel, Workspace settings…
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .h(px(layout::HEADER))
                    .px(px(space::S2))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        button(
                            "workspace-menu",
                            workspace.name.clone(),
                            ButtonStyle::Ghost,
                            &self.header_button,
                            theme,
                        )
                        .trailing_icon(Icon::ChevronDown)
                        .aria_label(format!("{}: workspace menu", workspace.name))
                        .aria_expanded(self.header_menu.is_open())
                        .flex_1()
                        .min_w_0()
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.open_header_menu(window, cx);
                        }))
                        .child(self.header_at.track()),
                    )
                    .child(text::readable(
                        "server-workspace-kind",
                        workspace.kind.label(),
                        text::muted,
                        theme,
                    )),
            )
            .child(list_area);
        let main = self.server_channel(
            workspace,
            open.as_ref(),
            store.list.is_some(),
            theme,
            window,
            cx,
        );
        ServerParts {
            sidebar: sidebar.into_any_element(),
            main: main.into_any_element(),
            channel: open,
        }
    }

    /// The channel list (a tree, one tab stop), with a team's "Channels"
    /// heading above it.
    fn server_tree(
        &mut self,
        workspace: &Workspace,
        list: &WorkspaceChannels,
        marks: Marks<'_>,
        lines: &[Line],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let may_create = list.may_create_channels;
        let heading = (workspace.kind == WorkspaceKind::Team).then(|| {
            let plus = may_create.then(|| self.create_button(None, "Create channel", theme, cx));
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .px(px(space::S2))
                .child(row_heading(
                    "server-channels-heading",
                    "Channels",
                    2,
                    Density::Nav,
                    theme,
                ))
                .children(plus)
        });
        let rows: Vec<AnyElement> = lines
            .iter()
            .filter_map(|line| self.server_line(line, list, marks, theme, cx))
            .collect();
        let tree = div()
            .id("server-channels")
            .key_context(ROVING)
            .role(Role::Tree)
            .aria_label("Channels")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .px(px(space::S2))
            .pb(px(space::S3))
            .on_action(cx.listener(|v, _: &SelectNext, w, cx| v.server_step(Step::By(1), w, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, w, cx| v.server_step(Step::By(-1), w, cx)))
            .on_action(cx.listener(|v, _: &SelectFirst, w, cx| v.server_step(Step::First, w, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, w, cx| v.server_step(Step::Last, w, cx)))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                let m = &event.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.shift {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "left" => {
                        view.server_left(window, cx);
                        cx.stop_propagation();
                    }
                    "right" => {
                        view.server_right(window, cx);
                        cx.stop_propagation();
                    }
                    _ => view.server_type_ahead(event, window, cx),
                }
            }))
            .children(rows)
            .when(lines.is_empty(), |d| {
                d.child(text::readable(
                    "server-channels-none",
                    "No channels you can see yet.",
                    text::muted,
                    theme,
                ))
            });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .pt(px(space::S2))
            .children(heading)
            .child(tree)
    }

    /// A **+** that opens Create channel (in `category`, if given).
    fn create_button(
        &mut self,
        category: Option<&str>,
        label: &str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let key = category.unwrap_or_default().to_owned();
        let handle = self
            .server
            .create
            .entry(key.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let id: SharedString = if key.is_empty() {
            "server-create-channel".into()
        } else {
            format!("server-create-in:{key}").into()
        };
        let category: Option<SharedString> = category.map(|c| c.to_owned().into());
        icon_button(id, Icon::Plus, label.to_owned(), &handle, theme)
            .compact()
            .on_click(cx.listener(move |view, _, window, cx| match &category {
                Some(category) => {
                    view.open_create_in(CreateKind::Channel, Some(category.clone()), window, cx)
                }
                None => view.open_create(CreateKind::Channel, window, cx),
            }))
    }

    /// One row: a category's header (with its **+**) or a channel.
    fn server_line(
        &mut self,
        line: &Line,
        list: &WorkspaceChannels,
        marks: Marks<'_>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Marks { open, active } = marks;
        let c = theme.colors;
        let handle = self
            .server
            .rows
            .get(&line.row)?
            .clone()
            .tab_stop(active == Some(&line.row));
        let row = line.row.clone();
        let click = cx.listener(move |view, _, _, cx| view.activate_server_row(row.clone(), cx));
        match &line.row {
            ServerRow::Category(id) => {
                let category = list.category(id)?;
                let expanded = !self.server.collapsed.contains(id);
                focus::name(&handle, format!("category:{}", category.name), cx);
                let selector = format!("server-category:{}", category.name);
                let item = list_item(
                    SharedString::from(selector.clone()),
                    Role::TreeItem,
                    category.name.clone(),
                )
                .density(Density::Nav)
                .focusable(&handle)
                .aria_level(1)
                .aria_expanded(expanded)
                .debug_selector(move || selector.clone())
                .flex_1()
                .min_w_0()
                .on_click(click)
                .child(icon::icon(
                    if expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    c.text_muted,
                ))
                .child(text::caption(category.name.to_uppercase(), theme));
                let plus = list.may_create_channels.then(|| {
                    let label = format!("Create channel in {}", category.name);
                    self.create_button(Some(id), &label, theme, cx)
                });
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .mt(px(space::S2))
                        .child(item)
                        .children(plus)
                        .into_any_element(),
                )
            }
            ServerRow::Channel(id) => {
                let channel = list.channel(id)?;
                focus::name(&handle, format!("channel:{}", channel.name), cx);
                let selector = format!("server-channel:{}", channel.name);
                Some(
                    list_item(
                        SharedString::from(selector.clone()),
                        Role::TreeItem,
                        channel_label(channel),
                    )
                    .density(Density::Nav)
                    .focusable(&handle)
                    .selected(open == Some(&line.row))
                    .aria_level(line.level)
                    .debug_selector(move || selector.clone())
                    .on_click(click)
                    .child(lead(icon::icon(Icon::Hash, c.text_muted)))
                    .child(text::name(channel.name.clone(), Emphasis::Normal, theme))
                    .into_any_element(),
                )
            }
        }
    }

    /// The main area: the open channel's header, its messages (or "No
    /// messages yet" with Invite people), and the composer (or why there
    /// is none).
    fn server_channel(
        &mut self,
        workspace: &Workspace,
        open: Option<&Channel>,
        loaded: bool,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let name: Option<String> = open.map(|ch| ch.name.clone()).or_else(|| {
            (!loaded).then(|| {
                workspace.default_channel.as_ref().map_or_else(
                    || kizuna_session::channels::GENERAL.to_owned(),
                    |d| d.name.clone(),
                )
            })
        });
        let title = name
            .as_ref()
            .map_or_else(|| workspace.name.clone(), |n| format!("# {n}"));
        let header = screen::header("server-channel-title", title.clone(), 1, theme)
            .debug_selector(|| "server-channel-header".into())
            .when_some(open, |h, ch| {
                let count = members(ch.member_count);
                let selector = format!("server-channel-members:{count}");
                h.subtitle("server-channel-topic", ch.topic.clone()).child(
                    text::readable("server-channel-members", count, text::muted, theme)
                        .flex_none()
                        .debug_selector(move || selector.clone()),
                )
            });
        let invite = |view: &Self, cx: &mut Context<Self>| {
            button(
                "server-invite",
                "Invite people",
                ButtonStyle::Primary,
                &view.server_invite,
                theme,
            )
            .leading_icon(Icon::Users)
            .on_click(cx.listener(|view, _, window, cx| view.open_invite(window, cx)))
        };
        let shown = open.map(|ch| self.server_messages_shown(ch, theme, cx));
        let mut entry = None;
        let body: Option<AnyElement> = match (open, shown) {
            (Some(_), Some(Shown::List(list, focus))) => {
                entry = Some(focus);
                Some(list)
            }
            (Some(_), Some(Shown::Loading(placeholders))) => Some(placeholders),
            (Some(_), Some(Shown::Failed(why, retry))) => {
                entry = Some(retry);
                Some(why)
            }
            (Some(ch), _) => {
                // The channel has no messages at all.
                let start = if ch.can_post {
                    "Send a message, or invite people to talk here."
                } else {
                    "New messages show up here."
                };
                entry = Some(self.server_invite.clone());
                Some(
                    empty_state(
                        "server-channel-empty",
                        Icon::Hash,
                        "No messages yet",
                        start,
                        theme,
                    )
                    .debug_selector(|| "server-channel-empty".into())
                    .child(invite(self, cx))
                    .into_any_element(),
                )
            }
            (None, _) if loaded => Some(
                empty_state(
                    "server-channel-empty",
                    Icon::Hash,
                    "No channels yet",
                    "There are no channels you can see here yet.",
                    theme,
                )
                .child(invite(self, cx))
                .into_any_element(),
            ),
            (None, _) => None,
        };
        if let Some(entry) = &entry {
            self.regions.set_entry(MESSAGES, entry);
        }
        let mut writer = None;
        let composer: Option<AnyElement> = open.map(|ch| {
            if ch.can_post {
                let (element, focus) = self.server_composer(&workspace.id, ch, theme, window, cx);
                writer = Some(focus);
                return element;
            }
            let (glyph, words, id) = (
                Icon::Eye,
                format!("You can't post in #{}, but you can read it.", ch.name),
                "server-composer-read-only",
            );
            div()
                .flex_none()
                .p(px(space::S4))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .px(px(space::S3))
                        .py(px(space::S2))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(c.border_subtle)
                        .bg(c.bg_sunken)
                        .child(icon::icon(glyph, c.text_muted))
                        .child(
                            text::readable(id, words, text::muted, theme)
                                .debug_selector(move || id.into()),
                        ),
                )
                .into_any_element()
        });
        let has_list = entry.as_ref().is_some_and(|e| *e != self.server_invite);
        let body = div()
            .id("server-messages")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .justify_center()
            .when(!has_list, |d| d.items_center())
            .when(body.is_some(), |d| {
                d.track_focus(self.regions.container(MESSAGES))
            })
            .children(body);
        // The composer is a region only when there is one to write in.
        let composer = div()
            .id("server-composer-region")
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .when(writer.is_some(), |d| {
                d.track_focus(self.regions.container(COMPOSER))
            })
            .children(composer);
        if let Some(writer) = &writer {
            self.regions.set_entry(COMPOSER, writer);
        }
        div()
            .id("server-channel")
            .debug_selector(|| "server-workspace".into())
            .role(Role::Main)
            .aria_label(title)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .child(header)
            .child(body)
            .child(composer)
            .children(self.server_arrivals_region())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, name: &str, category: Option<&str>, position: i32) -> Channel {
        Channel {
            id: id.into(),
            workspace_id: "w".into(),
            kind: kizuna_session::ChannelKind::Text,
            category_id: category.map(str::to_owned),
            name: name.into(),
            topic: String::new(),
            position,
            member_count: 3,
            is_private: false,
            created_by: None,
            created_at_ms: 1,
            can_post: true,
        }
    }

    fn category(id: &str, name: &str, position: i32) -> kizuna_session::Category {
        kizuna_session::Category {
            id: id.into(),
            workspace_id: "w".into(),
            name: name.into(),
            position,
        }
    }

    fn list() -> WorkspaceChannels {
        let mut list = WorkspaceChannels {
            workspace_id: "w".into(),
            categories: vec![
                category("info", "Information", 0),
                category("text", "Text", 1),
            ],
            channels: vec![
                channel("1", "general", Some("text"), 0),
                channel("2", "rules", Some("info"), 0),
                channel("3", "announcements", Some("info"), 1),
                channel("4", "lobby", None, 0),
            ],
            channel_list: kizuna_session::ChannelList::All,
            may_create_channels: true,
            may_create_categories: true,
        };
        list.sort();
        list
    }

    fn names(lines: &[Line]) -> Vec<(&str, usize)> {
        lines.iter().map(|l| (l.name.as_str(), l.level)).collect()
    }

    #[test]
    fn a_team_lists_every_channel_a_to_z_and_a_community_by_category() {
        let list = list();
        let none = HashSet::new();
        assert_eq!(
            names(&lines(WorkspaceKind::Team, &list, &none)),
            [
                ("announcements", 1),
                ("general", 1),
                ("lobby", 1),
                ("rules", 1)
            ]
        );
        assert_eq!(
            names(&lines(WorkspaceKind::Community, &list, &none)),
            [
                ("lobby", 1),
                ("Information", 1),
                ("rules", 2),
                ("announcements", 2),
                ("Text", 1),
                ("general", 2)
            ]
        );
        let folded = HashSet::from(["info".to_owned()]);
        assert_eq!(
            names(&lines(WorkspaceKind::Community, &list, &folded)),
            [
                ("lobby", 1),
                ("Information", 1),
                ("Text", 1),
                ("general", 2)
            ]
        );
    }

    #[test]
    fn rows_and_counts_read_plainly() {
        let mut rules = channel("2", "rules", None, 0);
        assert_eq!(channel_label(&rules), "# rules");
        rules.can_post = false;
        assert_eq!(channel_label(&rules), "# rules, read only");
        assert_eq!(members(1), "1 member");
        assert_eq!(members(3), "3 members");
        let rights = Rights::Known {
            channels: true,
            categories: false,
        };
        assert!(rights.channels() && !rights.categories());
        assert_eq!(rights.why_not(), NEEDS_PERMISSION);
        assert!(!Rights::Loading.channels());
    }
}

#[cfg(test)]
mod shell_tests {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use kizuna_session::{
        Backend, BackendError, Command, CommandId, Event, Invite, MockBackend, Push, Session,
        Status, WorkspaceKind,
    };

    use super::super::views::tests::{focused, key, press};
    use super::super::workspaces::tests::{make_kind, on_a_server, on_a_server_with, settle};
    use super::*;

    /// The mock, plus what a test pushes and fetches it makes fail.
    struct Rigged {
        inner: MockBackend,
        pushes: Rc<RefCell<Vec<Event>>>,
        fail_fetches: Rc<RefCell<bool>>,
        failing: HashSet<CommandId>,
    }

    impl Backend for Rigged {
        fn send(&mut self, command: Command, now: Instant) -> CommandId {
            let fetch = matches!(command, Command::FetchChannels { .. });
            let id = self.inner.send(command, now);
            if fetch && *self.fail_fetches.borrow() {
                self.failing.insert(id);
            }
            id
        }

        fn resend(&mut self, id: CommandId, command: Command, now: Instant) {
            self.inner.resend(id, command, now);
        }

        fn poll(&mut self, now: Instant) -> Vec<Event> {
            let mut events: Vec<Event> = self
                .inner
                .poll(now)
                .into_iter()
                .map(|e| match e {
                    Event::Reply(id, _) if self.failing.remove(&id) => {
                        Event::Reply(id, Err(BackendError::Server("down".into())))
                    }
                    e => e,
                })
                .collect();
            events.append(&mut self.pushes.borrow_mut());
            events
        }

        fn next_wake(&self) -> Option<Instant> {
            self.inner.next_wake()
        }

        fn status(&self) -> Status {
            self.inner.status()
        }
    }

    type Levers = (Rc<RefCell<Vec<Event>>>, Rc<RefCell<bool>>);

    fn rigged(
        cx: &mut TestAppContext,
        set_up: impl FnOnce(&mut MockBackend),
    ) -> (
        Entity<ShellView>,
        Entity<Session>,
        Levers,
        &mut VisualTestContext,
    ) {
        let levers: Levers = Default::default();
        let (pushes, fail) = levers.clone();
        let (view, session, cx) = on_a_server_with(
            move |mut inner| {
                set_up(&mut inner);
                Box::new(Rigged {
                    inner,
                    pushes,
                    fail_fetches: fail,
                    failing: HashSet::new(),
                })
            },
            cx,
        );
        (view, session, levers, cx)
    }

    fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    fn top(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
        f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
    }

    /// The open channel's name.
    fn opened(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, cx| {
            let w = v.server_workspace(cx).expect("a real workspace");
            let list = Store::of(&w.id, cx).list.expect("loaded");
            v.open_channel(&w, &list)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        })
    }

    fn workspace_id(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, _| v.workspace.to_string())
    }

    /// The workspace menu's items: id, unavailable, why.
    fn menu(
        view: &Entity<ShellView>,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, bool, Option<String>)> {
        view.update_in(cx, |v, window, cx| v.open_header_menu(window, cx));
        cx.run_until_parked();
        let items = view.read_with(cx, |v, cx| {
            let menu = v.header_menu.view().expect("the workspace menu");
            menu.read(cx)
                .items()
                .iter()
                .map(|i| {
                    (
                        i.id.to_string(),
                        i.disabled,
                        i.detail.as_ref().map(ToString::to_string),
                    )
                })
                .collect()
        });
        view.update_in(cx, |v, window, cx| v.header_menu.close(window, cx));
        cx.run_until_parked();
        items
    }

    fn into_list(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(SIDEBAR, window, cx);
        });
        cx.run_until_parked();
        focused(view, cx)
    }

    #[gpui::test]
    fn a_team_lists_general_and_random_a_to_z_and_opens_them(cx: &mut TestAppContext) {
        let (view, _session, cx) = on_a_server(cx);
        make_kind(&_session, cx, "Book club", WorkspaceKind::Team);
        assert!(shows(cx, "server-channel:general") && shows(cx, "server-channel:random"));
        assert!(top(cx, "server-channel:general") < top(cx, "server-channel:random"));
        assert!(!shows(cx, "server-category:Information"), "no categories");
        assert_eq!(opened(&view, cx), "general", "opens on #general");
        assert!(shows(cx, "server-channel-members:1 member"));
        assert!(shows(cx, "server-composer"));

        // One tab stop: ↓ ↑ move, typing jumps, Enter opens.
        assert_eq!(into_list(&view, cx), "channel:general");
        assert_eq!(key(&view, cx, "down"), "channel:random");
        assert_eq!(key(&view, cx, "up"), "channel:general");
        assert_eq!(key(&view, cx, "r"), "channel:random");
        press(&view, cx, "enter");
        assert_eq!(opened(&view, cx), "random");

        // Their own team: Create channel by the heading too.
        let plus = view.read_with(cx, |v, _| v.server.create.get("").cloned());
        let plus = plus.expect("the Channels heading's +");
        view.update_in(cx, |_, window, cx| window.focus(&plus, cx));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "button:Create channel");
    }

    #[gpui::test]
    fn a_community_lists_its_categories_in_order_and_they_collapse(cx: &mut TestAppContext) {
        let (view, session, cx) = on_a_server(cx);
        make_kind(&session, cx, "Garden", WorkspaceKind::Community);
        let order = [
            "server-category:Information",
            "server-channel:rules",
            "server-channel:announcements",
            "server-category:Text channels",
            "server-channel:general",
        ];
        let tops: Vec<f32> = order.iter().map(|s| top(cx, s)).collect();
        assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
        assert_eq!(opened(&view, cx), "general");

        // ← on a channel goes to its category; ← again collapses it.
        assert_eq!(into_list(&view, cx), "channel:general");
        assert_eq!(key(&view, cx, "left"), "category:Text channels");
        assert_eq!(key(&view, cx, "up up up"), "category:Information");
        key(&view, cx, "left");
        assert!(!shows(cx, "server-channel:rules"), "collapsed: hidden");
        assert!(view.read_with(cx, |v, _| v.server.collapsed.len() == 1));
        assert_eq!(
            key(&view, cx, "down"),
            "category:Text channels",
            "skips what is hidden"
        );
        // Enter folds and unfolds too.
        press(&view, cx, "enter");
        assert!(!shows(cx, "server-channel:general"));
        press(&view, cx, "enter");
        assert!(shows(cx, "server-channel:general"));
        // → opens a collapsed category, then goes into it.
        assert_eq!(key(&view, cx, "up right"), "category:Information");
        assert!(shows(cx, "server-channel:rules"));
        assert_eq!(key(&view, cx, "right"), "channel:rules");

        // The owner may create in each category.
        let plus = view.read_with(cx, |v, _| v.server.create.len());
        assert_eq!(plus, 2, "a + on each category");
    }

    #[gpui::test]
    fn a_member_sees_the_header_read_only_channels_and_no_create(cx: &mut TestAppContext) {
        let (view, session, _, cx) = rigged(cx, |mock| {
            let theirs = kizuna_session::Workspace {
                id: "6a0c7a52-9a52-4c43-9c5b-2a58b8d4e7a1".into(),
                slug: "garden".into(),
                name: "Garden".into(),
                kind: WorkspaceKind::Community,
                owner_id: "someone".into(),
                default_channel: None,
                member_count: 4,
                created_at_ms: 1,
                joined_at_ms: 1,
                visibility: kizuna_session::WorkspaceVisibility::Private,
            };
            mock.add_invite_to(
                theirs.clone(),
                Invite {
                    code: "8XK2PQ7M4D9R".into(),
                    workspace_id: theirs.id.clone(),
                    created_by: "someone".into(),
                    created_by_name: "Grace".into(),
                    uses: 0,
                    max_uses: None,
                    expires_at_ms: None,
                    created_at_ms: 1,
                    revoked: false,
                },
            );
        });
        session.update(cx, |s, cx| {
            s.accept_invite("8XK2PQ7M4D9R", cx);
        });
        settle(cx);
        assert_eq!(opened(&view, cx), "general");
        // Four before them, and them.
        assert!(
            shows(cx, "server-channel-members:5 members"),
            "the server's count"
        );

        // #rules: the header, and that they can't post there.
        into_list(&view, cx);
        assert_eq!(key(&view, cx, "home down"), "channel:rules");
        press(&view, cx, "enter");
        assert_eq!(opened(&view, cx), "rules");
        assert!(shows(cx, "server-channel-header"));
        assert!(shows(cx, "server-channel-members:5 members"));
        assert!(shows(cx, "server-composer-read-only"));
        assert!(!shows(cx, "server-composer"));

        // No creating here: listed, unavailable, saying why; no +.
        let items = menu(&view, cx);
        let create: Vec<_> = items
            .iter()
            .filter(|(id, ..)| id.starts_with("create-"))
            .cloned()
            .collect();
        assert_eq!(
            create,
            [
                (
                    "create-channel".to_owned(),
                    true,
                    Some(NEEDS_PERMISSION.to_owned())
                ),
                (
                    "create-category".to_owned(),
                    true,
                    Some(NEEDS_PERMISSION.to_owned())
                ),
            ]
        );
        assert!(view.read_with(cx, |v, _| v.server.create.is_empty()));
        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"create-channel".into(), window, cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()), "refused");
    }

    #[gpui::test]
    fn a_channel_made_here_opens_and_one_made_elsewhere_appears(cx: &mut TestAppContext) {
        let (view, session, (pushes, _), cx) = rigged(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let workspace = workspace_id(&view, cx);
        // The menu offers creating: the owner may.
        let items = menu(&view, cx);
        assert!(
            items
                .iter()
                .any(|(id, off, _)| id == "create-channel" && !off)
        );

        // Made by this session: it appears and opens.
        session.update(cx, |s, cx| {
            s.create_channel(workspace.clone(), "ideas", None, "", cx);
        });
        settle(cx);
        assert!(shows(cx, "server-channel:ideas"));
        assert_eq!(opened(&view, cx), "ideas");

        // Made by someone else: it appears; what is open stays.
        let news = Channel {
            id: "0b6c9c8e-2f53-4bb0-9a3c-1f3f5c0f1d2e".into(),
            workspace_id: workspace,
            kind: kizuna_session::ChannelKind::Text,
            category_id: None,
            name: "news".into(),
            topic: String::new(),
            position: 9,
            member_count: 1,
            is_private: false,
            created_by: Some("someone".into()),
            created_at_ms: 1,
            can_post: true,
        };
        pushes
            .borrow_mut()
            .push(Event::Pushed(Push::ChannelCreated(news)));
        session.update(cx, |s, cx| s.retry_now(cx));
        cx.run_until_parked();
        assert!(shows(cx, "server-channel:news"));
        assert_eq!(opened(&view, cx), "ideas");
        assert!(top(cx, "server-channel:ideas") < top(cx, "server-channel:news"));
    }

    #[gpui::test]
    fn channels_that_fail_to_load_say_so_and_retry(cx: &mut TestAppContext) {
        let (view, session, (_, fail), cx) = rigged(cx, |_| {});
        *fail.borrow_mut() = true;
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        assert!(shows(cx, "server.channels:error"));
        assert!(!shows(cx, "server-channel:general"));
        let items = menu(&view, cx);
        assert!(items.iter().any(|(id, off, why)| id == "create-channel"
            && *off
            && why.as_deref() == Some("Unavailable")));

        // Retry: it loads.
        *fail.borrow_mut() = false;
        view.update_in(cx, |_, window, cx| {
            window.focus_next(cx);
        });
        let retry = (0..40).find(|_| {
            if focused(&view, cx) == "button:Retry" {
                return true;
            }
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
            false
        });
        assert!(retry.is_some(), "Retry is reachable by keyboard");
        press(&view, cx, "enter");
        // Loading, then loaded.
        assert!(shows(cx, "server.channels:loading"));
        settle(cx);
        assert!(shows(cx, "server-channel:general"));
    }

    /// A real workspace is laid out as a sample is (the sample is the
    /// spec): the sidebar resizes and collapses, the right panel opens with
    /// the channel's own details and resizes, and the panels whose slices
    /// haven't landed open in place, saying they are coming.
    #[gpui::test]
    fn a_real_workspace_is_laid_out_as_a_sample_is(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point};

        let wide = |cx: &mut VisualTestContext, s: &'static str| {
            cx.debug_bounds(s).map(|b| f32::from(b.size.width))
        };
        let drag = |cx: &mut VisualTestContext, splitter: &'static str, dx: f32| {
            let from = cx.debug_bounds(splitter).expect(splitter).center();
            let to = point(from.x + px(dx), from.y);
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
        };
        let (view, session, cx) = on_a_server(cx);
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        assert!(shows(cx, "server-workspace"));

        // The sidebar: its splitter resizes it, ⌘⇧D collapses and restores.
        let start = view.read_with(cx, |v, _| v.sizes.sidebar);
        assert_eq!(wide(cx, "server-sidebar"), Some(start));
        drag(cx, "sidebar-splitter", 40.0);
        assert_eq!(wide(cx, "server-sidebar"), Some(start + 40.0));
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        cx.run_until_parked();
        assert!(!shows(cx, "server-sidebar"), "collapsed");
        assert!(shows(cx, "sidebar-splitter"), "and can be brought back");
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        cx.run_until_parked();
        assert_eq!(wide(cx, "server-sidebar"), Some(start + 40.0));

        // ⌘.: the open channel's own details, never the sample's.
        view.update_in(cx, |v, window, cx| v.toggle_right_panel(window, cx));
        cx.run_until_parked();
        assert!(shows(cx, "details"));
        assert!(shows(cx, "details-name:general"), "the real channel");
        let panel = wide(cx, "details").expect("details");
        drag(cx, "right-splitter", -40.0);
        assert_eq!(wide(cx, "details"), Some(panel + 40.0), "resizes");

        // Members, Pinned messages, Files: open in place, coming soon.
        view.update_in(cx, |v, window, cx| v.show_members(window, cx));
        cx.run_until_parked();
        assert!(shows(cx, "server-soon-members"));
        view.update_in(cx, |v, window, cx| {
            v.show_side(kizuna_feature_messaging::PanelKind::Pins, window, cx);
        });
        cx.run_until_parked();
        assert!(shows(cx, "server-soon-pins"));
        view.update_in(cx, |v, window, cx| v.close_panel(window, cx));
        cx.run_until_parked();
        assert!(!shows(cx, "details"));

        // A narrow window: the sidebar goes over the main pane, as a
        // sample's does.
        cx.simulate_resize(gpui::size(px(560.0), px(800.0)));
        cx.run_until_parked();
        assert!(!shows(cx, "server-sidebar"));
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        cx.run_until_parked();
        assert!(shows(cx, "server-sidebar"), "peeks over the messages");
    }

    #[gpui::test]
    fn samples_keep_their_own_sidebar(cx: &mut TestAppContext) {
        let (view, session, cx) = on_a_server(cx);
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let sample = view.read_with(cx, |v, _| v.workspaces[1].id.clone());
        view.update(cx, |v, cx| v.choose_workspace(sample, cx));
        cx.run_until_parked();
        assert!(!shows(cx, "server-workspace"));
        assert!(shows(cx, "sidebar"));
        // Its menu is the sample's: everything offered.
        let items = menu(&view, cx);
        assert!(
            items
                .iter()
                .filter(|(id, ..)| id.starts_with("create-"))
                .all(|(_, off, why)| !off && why.is_none()),
            "{items:?}"
        );
    }
}
