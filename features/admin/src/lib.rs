//! Workspace settings (slice 1.10, §6.3 "Settings: workspace"): the
//! administration of a workspace, as a full-window page over the shell.
//!
//! [`WorkspaceSettings`] has a header ("Kizuna settings" and a close
//! button), its own navigation on the left and the chosen page on the
//! right:
//!
//! - **Overview**: name, description, icon, a few numbers, the default
//!   channel.
//! - **Roles**: the hierarchy (reorder by dragging, or ⌥⇧↑ / ⌥⇧↓), the
//!   chosen role's editor, and the permission matrix.
//! - **Channel permissions**: a channel's overwrites, each permission
//!   Allow / Inherit / Deny.
//! - **Members**: everyone (1,284, drawn lazily), their roles, and kick,
//!   ban and time-out.
//! - **Invites**, **Moderation** (slow mode, automod, bans), **Audit log**,
//!   **Retention**, **Legal holds**, **eDiscovery export**,
//!   **Integrations** and **Agents**.
//!
//! **Keys.** The navigation is one tab stop: ↑ ↓ (Home, End) choose a page
//! as they move; Enter goes into the page. Tab walks the page's controls;
//! Esc (when no menu, dialog or field takes it) closes the settings, as
//! does the close button. Lists are one tab stop each, with arrows.
//!
//! All of it is mock: changes live in memory ([`model::Admin`]) and are
//! written to the audit log as they happen.

mod agents;
mod audit;
mod channel_perms;
mod ediscovery;
mod holds;
mod integrations;
mod invites;
mod members;
pub mod model;
mod moderation;
mod overview;
mod retention;
mod roles;
mod ui;

pub use agents::{Agents, AgentsEvent};
pub use audit::AuditLog;
pub use channel_perms::ChannelPermissions;
pub use ediscovery::Ediscovery;
pub use holds::LegalHolds;
pub use integrations::Integrations;
pub use invites::Invites;
pub use members::Members;
pub use model::Admin;
pub use moderation::Moderation;
pub use overview::Overview;
pub use retention::Retention;
pub use roles::Roles;

use gpui::{
    AnyView, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, div, prelude::*, px,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, ROVING};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::{Place, ScreenInfo};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, Shortcut,
    TypographyExt, typography,
};

const AREA: &str = "Settings: workspace";

macro_rules! page {
    ($id:literal, $name:literal, [$($covers:literal),*], $page:literal) => {
        ScreenInfo {
            id: $id,
            name: $name,
            area: AREA,
            place: Place::Page,
            covers: &[$($covers),*],
            path: concat!("Workspace menu → Workspace settings → ", $page),
        }
    };
}

/// This crate's parts of the inventory (§6.3 "Settings: workspace"), in
/// the navigation's order.
pub const SCREENS: [ScreenInfo; 12] = [
    page!(
        "admin.overview",
        "Workspace overview",
        ["Overview"],
        "Overview"
    ),
    page!(
        "admin.roles",
        "Roles and permissions",
        [
            "Roles",
            "Roles › editor",
            "Roles › hierarchy drag",
            "Roles › permission matrix"
        ],
        "Roles"
    ),
    page!(
        "admin.channel-permissions",
        "Channel permissions",
        ["Channel permissions", "Channel permissions › overwrites"],
        "Channel permissions"
    ),
    page!(
        "admin.members",
        "Workspace members",
        [
            "Members",
            "Members › search",
            "Members › roles",
            "Members › kick/ban/timeout"
        ],
        "Members"
    ),
    page!("admin.invites", "Invites", ["Invites"], "Invites"),
    page!(
        "admin.moderation",
        "Moderation",
        ["Moderation", "Moderation › slow mode", "Moderation › bans"],
        "Moderation"
    ),
    page!(
        "admin.audit-log",
        "Audit log",
        ["Audit log viewer"],
        "Audit log"
    ),
    page!("admin.retention", "Retention", ["Retention"], "Retention"),
    page!(
        "admin.legal-holds",
        "Legal holds",
        ["Legal holds"],
        "Legal holds"
    ),
    page!(
        "admin.ediscovery",
        "eDiscovery export",
        ["eDiscovery export"],
        "eDiscovery export"
    ),
    page!(
        "admin.integrations",
        "Integrations",
        ["Integrations"],
        "Integrations"
    ),
    page!("admin.agents", "Agents", ["Agents"], "Agents"),
];

/// The navigation: each page's label, and the group heading above it.
const NAV: [(&str, Option<&str>); 12] = [
    ("Overview", Some("Workspace")),
    ("Roles", None),
    ("Channel permissions", None),
    ("Members", None),
    ("Invites", None),
    ("Moderation", Some("Safety")),
    ("Audit log", None),
    ("Retention", Some("Compliance")),
    ("Legal holds", None),
    ("eDiscovery export", None),
    ("Integrations", Some("Apps")),
    ("Agents", None),
];

actions!(
    admin,
    [
        /// Move the focused role up the hierarchy.
        MoveRoleUp,
        /// Move the focused role down the hierarchy.
        MoveRoleDown,
        /// Permission matrix: the cell above.
        CellUp,
        /// Permission matrix: the cell below.
        CellDown,
        /// Permission matrix: the cell to the left.
        CellLeft,
        /// Permission matrix: the cell to the right.
        CellRight
    ]
);

/// Key context of the roles list.
const ROLE_LIST: &str = "RoleList";
/// Key context of the permission matrix.
const GRID: &str = "PermissionGrid";

/// Workspace settings' shortcuts.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const GROUP: &str = "Workspace settings";
    vec![
        Shortcut::new::<MoveRoleUp>(
            "admin.role-up",
            "Move a role up",
            GROUP,
            "alt-shift-up",
            Some(ROLE_LIST),
        ),
        Shortcut::new::<MoveRoleDown>(
            "admin.role-down",
            "Move a role down",
            GROUP,
            "alt-shift-down",
            Some(ROLE_LIST),
        ),
        Shortcut::new::<CellUp>("admin.cell-up", "Cell above", GROUP, "up", Some(GRID)),
        Shortcut::new::<CellDown>("admin.cell-down", "Cell below", GROUP, "down", Some(GRID)),
        Shortcut::new::<CellLeft>(
            "admin.cell-left",
            "Cell to the left",
            GROUP,
            "left",
            Some(GRID),
        ),
        Shortcut::new::<CellRight>(
            "admin.cell-right",
            "Cell to the right",
            GROUP,
            "right",
            Some(GRID),
        ),
    ]
}

/// What the settings ask of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminEvent {
    /// Close the settings (the close button, or Esc).
    Close,
    /// Agents: "Open agent console".
    OpenAgents,
    /// Agents: "Connect an agent".
    ConnectAgent,
}

/// Every page, made once (each keeps its place while you look elsewhere).
struct Pages {
    overview: Entity<Overview>,
    roles: Entity<Roles>,
    channel_permissions: Entity<ChannelPermissions>,
    members: Entity<Members>,
    invites: Entity<Invites>,
    moderation: Entity<Moderation>,
    audit: Entity<AuditLog>,
    retention: Entity<Retention>,
    holds: Entity<LegalHolds>,
    ediscovery: Entity<Ediscovery>,
    integrations: Entity<Integrations>,
    agents: Entity<Agents>,
}

impl Pages {
    fn view(&self, ix: usize) -> AnyView {
        match ix {
            0 => self.overview.clone().into(),
            1 => self.roles.clone().into(),
            2 => self.channel_permissions.clone().into(),
            3 => self.members.clone().into(),
            4 => self.invites.clone().into(),
            5 => self.moderation.clone().into(),
            6 => self.audit.clone().into(),
            7 => self.retention.clone().into(),
            8 => self.holds.clone().into(),
            9 => self.ediscovery.clone().into(),
            10 => self.integrations.clone().into(),
            _ => self.agents.clone().into(),
        }
    }

    fn focus(&self, ix: usize, cx: &App) -> FocusHandle {
        match ix {
            0 => self.overview.focus_handle(cx),
            1 => self.roles.focus_handle(cx),
            2 => self.channel_permissions.focus_handle(cx),
            3 => self.members.focus_handle(cx),
            4 => self.invites.focus_handle(cx),
            5 => self.moderation.focus_handle(cx),
            6 => self.audit.focus_handle(cx),
            7 => self.retention.focus_handle(cx),
            8 => self.holds.focus_handle(cx),
            9 => self.ediscovery.focus_handle(cx),
            10 => self.integrations.focus_handle(cx),
            _ => self.agents.focus_handle(cx),
        }
    }
}

/// The workspace settings page.
pub struct WorkspaceSettings {
    admin: Entity<Admin>,
    page: usize,
    nav: FocusHandle,
    close: FocusHandle,
    pages: Pages,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AdminEvent> for WorkspaceSettings {}

impl Focusable for WorkspaceSettings {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.nav.clone()
    }
}

impl WorkspaceSettings {
    /// The settings of the first workspace, at Overview.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let admin = cx.new(|_| Admin::new());
        let a = admin.clone();
        let pages = Pages {
            overview: cx.new(|cx| Overview::new(a.clone(), window, cx)),
            roles: cx.new(|cx| Roles::new(a.clone(), window, cx)),
            channel_permissions: cx.new(|cx| ChannelPermissions::new(a.clone(), window, cx)),
            members: cx.new(|cx| Members::new(a.clone(), window, cx)),
            invites: cx.new(|cx| Invites::new(a.clone(), window, cx)),
            moderation: cx.new(|cx| Moderation::new(a.clone(), window, cx)),
            audit: cx.new(|cx| AuditLog::new(a.clone(), window, cx)),
            retention: cx.new(|cx| Retention::new(a.clone(), window, cx)),
            holds: cx.new(|cx| LegalHolds::new(a.clone(), window, cx)),
            ediscovery: cx.new(|cx| Ediscovery::new(a.clone(), window, cx)),
            integrations: cx.new(|cx| Integrations::new(a.clone(), window, cx)),
            agents: cx.new(|cx| Agents::new(a.clone(), window, cx)),
        };
        let agent_events = cx.subscribe(&pages.agents, |_, _, e: &AgentsEvent, cx| {
            cx.emit(match e {
                AgentsEvent::OpenConsole => AdminEvent::OpenAgents,
                AgentsEvent::Connect => AdminEvent::ConnectAgent,
            });
        });
        let renamed = cx.observe(&admin, |_, _, cx| cx.notify());
        let nav = cx.focus_handle().tab_stop(true);
        focus::name(&nav, "list:Workspace settings", cx);
        let close = cx.focus_handle().tab_stop(true);
        Self {
            admin,
            page: 0,
            nav,
            close,
            pages,
            _subscriptions: vec![agent_events, renamed],
        }
    }

    /// Shows the page of screen `screen_id` (one of [`SCREENS`]); false if
    /// there's no such screen.
    pub fn select(&mut self, screen_id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let _ = window;
        let Some(ix) = SCREENS.iter().position(|s| s.id == screen_id) else {
            return false;
        };
        self.page = ix;
        cx.notify();
        true
    }

    /// The screen shown (its [`ScreenInfo`] id).
    #[must_use]
    pub fn current(&self) -> &'static str {
        SCREENS[self.page].id
    }

    /// The shared state (for tests and the shell).
    #[must_use]
    pub fn admin(&self) -> &Entity<Admin> {
        &self.admin
    }

    #[must_use]
    pub fn roles(&self) -> &Entity<Roles> {
        &self.pages.roles
    }

    #[must_use]
    pub fn members(&self) -> &Entity<Members> {
        &self.pages.members
    }

    fn go(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.page = ix.min(SCREENS.len() - 1);
        cx.notify();
    }

    /// Into the page: its first control.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.pages.focus(self.page, cx);
        window.focus(&target, cx);
    }
}

impl Render for WorkspaceSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let title = format!("{} settings", self.admin.read(cx).name);
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(layout::HEADER))
            .px(px(space::S4))
            .border_b_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("settings-heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_style(&typography::TITLE_3)
                    .child(title),
            )
            .child(
                icon_button(
                    "close-settings",
                    Icon::X,
                    "Close settings",
                    &self.close,
                    &theme,
                )
                .aria_keyshortcuts("Escape")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(AdminEvent::Close))),
            );
        let items = NAV.iter().enumerate().flat_map(|(i, (label, group))| {
            let selected = i == self.page;
            let heading = group.map(|g| {
                div()
                    .id(("nav-group", i))
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(g)
                    .px(px(space::S2))
                    .pt(px(if i == 0 { space::S1 } else { space::S4 }))
                    .pb(px(space::S1))
                    .type_style(&typography::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_muted)
                    .child(g)
                    .into_any_element()
            });
            let item = div()
                .id(("nav", i))
                .debug_selector(move || format!("nav-{i}"))
                .role(Role::Tab)
                .aria_label(*label)
                .aria_selected(selected)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(NAV.len())
                .when(selected, |d| d.aria_active_descendant().bg(c.bg_selected))
                .h(px(32.0))
                .flex()
                .items_center()
                .px(px(space::S2))
                .rounded(px(radius::MD))
                .type_style(if selected {
                    &typography::BODY_STRONG
                } else {
                    &typography::BODY
                })
                .text_color(if selected {
                    c.text_primary
                } else {
                    c.text_secondary
                })
                .cursor_pointer()
                .hover(|s| s.bg(c.bg_hover))
                .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                    if let ClickEvent::Mouse(_) = e {
                        v.go(i, cx);
                        w.focus(&v.nav, cx);
                    }
                }))
                .child(*label)
                .into_any_element();
            heading.into_iter().chain(std::iter::once(item))
        });
        let nav = div()
            .id("settings-nav")
            .track_focus(&self.nav)
            .key_context(ROVING)
            .role(Role::TabList)
            .aria_label("Workspace settings")
            .aria_orientation(gpui::Orientation::Vertical)
            .flex_none()
            .w(px(224.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S2))
            .bg(c.bg_sidebar)
            .border_r_1()
            .border_color(c.border_subtle)
            .focus_glow_on(&theme, c.bg_sidebar)
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| {
                let next = (v.page + 1).min(SCREENS.len() - 1);
                v.go(next, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| {
                let prev = v.page.saturating_sub(1);
                v.go(prev, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.go(0, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.go(SCREENS.len() - 1, cx)))
            .on_click(cx.listener(|v, e: &ClickEvent, w, cx| {
                if let ClickEvent::Keyboard(_) = e {
                    v.enter(w, cx);
                }
            }))
            .children(items);
        div()
            .id("workspace-settings")
            .key_context("WorkspaceSettings")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(AdminEvent::Close)))
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .child(header)
            .child(
                div().flex_1().min_h_0().flex().child(nav).child(
                    div()
                        .id("settings-page")
                        .role(Role::TabPanel)
                        .aria_label(NAV[self.page].0)
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(self.pages.view(self.page)),
                ),
            )
    }
}

#[cfg(test)]
mod tests;
