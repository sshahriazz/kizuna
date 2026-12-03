//! Nodes and channel placement (§6.3 "System Console"): the cluster's
//! nodes (roles, CPU, memory, connections, health) and which node each
//! channel's process lives on.
//!
//! **Moving.** "Move to…" on a channel offers the healthy nodes; **Drain**
//! on a node moves all its channels to the least busy healthy node and
//! takes it out of placement until **Undrain**. node-c starts unhealthy
//! (missed heartbeats), so its channels want moving.
//!
//! **Keys.** Each node's **Drain** / **Undrain**, then the placement table:
//! one tab stop; ↑ ↓ Home End move between channels, Enter opens "Move to…"
//! for the channel (↑ ↓ Enter in the menu, Esc closes it).

use gpui::{
    App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px, relative,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::{Severity, banner};
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use crate::mock::{self, MEMORY_TOTAL_MB, NODES};
use crate::supervision::column;
use crate::thousands;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeStatus {
    Healthy,
    /// Taken out of placement by an operator.
    Draining,
    /// Missing heartbeats.
    Unhealthy,
}

impl NodeStatus {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Healthy => "Healthy",
            Self::Draining => "Drained",
            Self::Unhealthy => "Unhealthy",
        }
    }
}

struct Node {
    name: &'static str,
    roles: &'static str,
    cpu: u32,
    memory_mb: u32,
    connections: u32,
    status: NodeStatus,
    drain: FocusHandle,
}

pub struct Nodes {
    nodes: Vec<Node>,
    /// (channel id, node index), in sidebar order.
    placement: Vec<(&'static str, usize)>,
    rows: RovingList,
    rows_at: Vec<TriggerBounds>,
    menu: Slot<ContextMenu>,
}

impl Focusable for Nodes {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.handle(self.rows.active())
    }
}

impl Nodes {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let nodes = NODES
            .iter()
            .map(|n| Node {
                name: n.name,
                roles: n.roles,
                cpu: n.cpu,
                memory_mb: n.memory_mb,
                connections: n.connections,
                status: if n.healthy {
                    NodeStatus::Healthy
                } else {
                    NodeStatus::Unhealthy
                },
                drain: cx.focus_handle().tab_stop(true),
            })
            .collect();
        let placement: Vec<_> = core::channels()
            .map(|c| (c.id, mock::placement(c.id)))
            .collect();
        let labels = placement
            .iter()
            .map(|(c, _)| SharedString::from(*c))
            .collect();
        let rows_at = placement.iter().map(|_| TriggerBounds::default()).collect();
        Self {
            nodes,
            placement,
            rows: RovingList::new(labels, false, cx),
            rows_at,
            menu: Slot::default(),
        }
    }

    /// The node channel `channel` lives on.
    #[must_use]
    pub fn node_of(&self, channel: &str) -> Option<&'static str> {
        self.placement
            .iter()
            .find(|(c, _)| *c == channel)
            .map(|&(_, n)| self.nodes[n].name)
    }

    #[must_use]
    pub fn status(&self, node: &str) -> Option<NodeStatus> {
        self.nodes.iter().find(|n| n.name == node).map(|n| n.status)
    }

    /// Channels on `node`.
    #[must_use]
    pub fn channels_on(&self, node: &str) -> Vec<&'static str> {
        let Some(ix) = self.nodes.iter().position(|n| n.name == node) else {
            return Vec::new();
        };
        self.placement
            .iter()
            .filter(|(_, n)| *n == ix)
            .map(|(c, _)| *c)
            .collect()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Moves `channel` to node `node`; `false` if it can't go there.
    pub fn move_channel(&mut self, channel: &str, node: &str, cx: &mut Context<Self>) -> bool {
        let Some(to) = self
            .nodes
            .iter()
            .position(|n| n.name == node && n.status == NodeStatus::Healthy)
        else {
            return false;
        };
        let Some(row) = self.placement.iter_mut().find(|(c, _)| *c == channel) else {
            return false;
        };
        row.1 = to;
        cx.notify();
        true
    }

    /// Drains node `ix` (its channels go to the least busy healthy node),
    /// or puts a drained one back.
    pub fn toggle_drain(&mut self, ix: usize, cx: &mut Context<Self>) {
        let node = &mut self.nodes[ix];
        if node.status == NodeStatus::Draining {
            node.status = NodeStatus::Healthy;
            node.connections = NODES[ix].connections;
            cx.notify();
            return;
        }
        node.status = NodeStatus::Draining;
        node.connections = 0;
        let healthy: Vec<usize> = (0..self.nodes.len())
            .filter(|&n| self.nodes[n].status == NodeStatus::Healthy)
            .collect();
        for k in 0..self.placement.len() {
            if self.placement[k].1 != ix {
                continue;
            }
            let least = healthy
                .iter()
                .copied()
                .min_by_key(|&n| self.placement.iter().filter(|(_, p)| *p == n).count());
            if let Some(to) = least {
                self.placement[k].1 = to;
            }
        }
        cx.notify();
    }

    fn open_move(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (channel, current) = self.placement[row];
        let items = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let item = MenuItem::new(n.name, n.name).checked(i == current);
                match n.status {
                    NodeStatus::Healthy => item.detail(n.roles),
                    other => item.detail(other.label()).disabled(true),
                }
            })
            .collect();
        let at = self.rows_at[row].get();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| {
                ContextMenu::below(format!("Move #{channel} to"), items, at, window, cx)
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(node) = e;
            v.menu.close(window, cx);
            v.move_channel(channel, node, cx);
        });
        self.menu.keep(picked);
    }

    fn node_card(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let n = &self.nodes[ix];
        let (dot, text) = match n.status {
            NodeStatus::Healthy => (c.success, c.success_text),
            NodeStatus::Draining => (c.text_muted, c.text_secondary),
            NodeStatus::Unhealthy => (c.danger, c.danger_text),
        };
        let channels = self.placement.iter().filter(|(_, p)| *p == ix).count();
        let memory = n.memory_mb as f32 / MEMORY_TOTAL_MB as f32;
        let meter = |label: &'static str, value: String, fill: f32| {
            let colour = if fill > 0.9 {
                c.danger
            } else if fill > 0.75 {
                c.warning
            } else {
                c.accent_solid
            };
            div()
                .flex()
                .flex_col()
                .gap(px(space::S1))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .type_style(&typography::SMALL)
                        .child(div().text_color(c.text_muted).child(label))
                        .child(value),
                )
                .child(
                    div()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(c.bg_hover)
                        .overflow_hidden()
                        .child(div().h_full().w(relative(fill.clamp(0.01, 1.0))).bg(colour)),
                )
        };
        let name = n.name;
        let label = format!(
            "{}, {}, {}: CPU {} %, memory {:.1} of {:.1} GB, {} connections, {} channels",
            n.name,
            n.status.label(),
            n.roles,
            n.cpu,
            n.memory_mb as f32 / 1024.0,
            MEMORY_TOTAL_MB as f32 / 1024.0,
            thousands(u64::from(n.connections)),
            channels
        );
        let drain_label = if n.status == NodeStatus::Draining {
            format!("Undrain {name}")
        } else {
            format!("Drain {name}")
        };
        div()
            .id(("node", ix))
            .debug_selector(move || format!("node-{name}"))
            .role(Role::ListItem)
            .aria_label(label)
            .flex_1()
            .min_w(px(220.0))
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(if n.status == NodeStatus::Unhealthy {
                c.danger
            } else {
                c.border_subtle
            })
            .shadow(theme.shadow(Elevation::Raised))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(icon::icon(Icon::Monitor, c.text_secondary))
                    .child(
                        div()
                            .flex_1()
                            .type_style(&typography::BODY_STRONG)
                            .child(n.name),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .type_style(&typography::CAPTION)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text)
                            .child(div().size(px(8.0)).rounded_full().bg(dot))
                            .child(n.status.label()),
                    ),
            )
            .child(
                div()
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_muted)
                    .child(n.roles),
            )
            .child(meter("CPU", format!("{} %", n.cpu), n.cpu as f32 / 100.0))
            .child(meter(
                "Memory",
                format!(
                    "{:.1} / {:.1} GB",
                    n.memory_mb as f32 / 1024.0,
                    MEMORY_TOTAL_MB as f32 / 1024.0
                ),
                memory,
            ))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .type_style(&typography::SMALL)
                    .child(div().text_color(c.text_muted).child(format!(
                        "{} connections",
                        thousands(u64::from(n.connections))
                    )))
                    .child(div().text_color(c.text_muted).child(format!(
                        "{channels} channel{}",
                        if channels == 1 { "" } else { "s" }
                    ))),
            )
            .child(
                button(
                    ("node-drain", ix),
                    drain_label,
                    ButtonStyle::Secondary,
                    &n.drain,
                    theme,
                )
                .compact()
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_drain(ix, cx))),
            )
    }

    fn placement_row(&self, row: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let (channel, node) = self.placement[row];
        let n = &self.nodes[node];
        let members = core::channel_by_id(channel).members;
        let handle = self.rows.handle(row);
        focus::name(&handle, format!("row:{channel}"), cx);
        let at_risk = n.status != NodeStatus::Healthy;
        div()
            .id(("placement", row))
            .debug_selector(move || format!("placement-{channel}"))
            .track_focus(&handle)
            .role(Role::Row)
            .aria_label(format!(
                "#{channel} on {}{}, {} members. Enter to move it.",
                n.name,
                if at_risk {
                    format!(" ({})", n.status.label().to_lowercase())
                } else {
                    String::new()
                },
                thousands(u64::from(members))
            ))
            .aria_row_index(row + 2)
            .relative()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .h(px(36.0))
            .px(px(space::S3))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, w, cx| v.open_move(row, w, cx)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .child(icon::icon(Icon::Hash, c.text_muted))
                    .child(channel),
            )
            .child(
                div()
                    .w(px(160.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S1_5))
                    .text_color(if at_risk {
                        c.danger_text
                    } else {
                        c.text_primary
                    })
                    .when(at_risk, |d| {
                        d.child(icon::icon(Icon::TriangleAlert, c.danger))
                    })
                    .child(n.name),
            )
            .child(
                div()
                    .w(px(96.0))
                    .text_right()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(thousands(u64::from(members))),
            )
            .child(
                div()
                    .w(px(96.0))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(space::S1))
                    .type_style(&typography::SMALL)
                    .text_color(c.accent_text)
                    .child("Move to…")
                    .child(icon::icon(Icon::ChevronDown, c.accent_text)),
            )
            .child(self.rows_at[row].track())
    }
}

impl Render for Nodes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rows.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let cards: Vec<_> = (0..self.nodes.len())
            .map(|i| self.node_card(i, &theme, cx).into_any_element())
            .collect();
        let rows: Vec<_> = (0..self.placement.len())
            .map(|r| self.placement_row(r, &theme, cx).into_any_element())
            .collect();
        let stranded: Vec<String> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.status == NodeStatus::Unhealthy)
            .filter_map(|(i, n)| {
                let k = self.placement.iter().filter(|(_, p)| *p == i).count();
                (k > 0).then(|| {
                    format!(
                        "{} is unhealthy and still has {k} channel{}. Move them to a healthy node, or drain it.",
                        n.name,
                        if k == 1 { "" } else { "s" }
                    )
                })
            })
            .collect();
        let table = focus::roving(
            div()
                .id("placement-table")
                .role(Role::Table)
                .aria_label("Channel placement")
                .aria_row_count(self.placement.len() + 1)
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .child(
                    div()
                        .id("placement-columns")
                        .role(Role::Row)
                        .aria_row_index(1)
                        .flex()
                        .gap(px(space::S3))
                        .px(px(space::S3))
                        .pb(px(space::S1))
                        .child(column("Channel", None, &theme))
                        .child(column("Node", Some(160.0), &theme))
                        .child(column("Members", Some(96.0), &theme).text_right())
                        .child(div().w(px(96.0))),
                )
                .children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.rows,
            |_, _, _, _| {},
            cx,
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(screen::header(
                "nodes-heading",
                "Nodes and channel placement",
                2,
                &theme,
            ))
            .child(
                screen::frame("console.nodes", "nodes", cx)
                    .flex_1()
                    .min_h_0()
                    .denied("The System Console is for operators. Ask a server operator.")
                    .child(
                        div()
                            .id("nodes-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(stranded.into_iter().enumerate().map(|(i, s)| {
                                banner(("nodes-unhealthy", i), Severity::Danger, s, &theme)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S4))
                                    .p(px(space::S4))
                                    .child(
                                        div()
                                            .id("node-cards")
                                            .role(Role::List)
                                            .aria_label("Nodes")
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(space::S3))
                                            .children(cards),
                                    )
                                    .child(
                                        div()
                                            .id("placement-heading")
                                            .role(Role::Heading)
                                            .aria_level(3)
                                            .aria_label("Channel placement")
                                            .pt(px(space::S2))
                                            .type_style(&typography::BODY_STRONG)
                                            .text_color(c.text_primary)
                                            .child("Channel placement"),
                                    )
                                    .child(table),
                            ),
                    ),
            )
            .children(self.menu.render())
    }
}
