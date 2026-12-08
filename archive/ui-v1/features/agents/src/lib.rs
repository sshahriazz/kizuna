//! Agents (slice 1.10, §6.3 "Agents (Phase 19)"): AI agents as members of
//! the workspace, each with only the access a person granted, every action
//! recorded, the risky ones waiting for a human, and one switch that stops
//! them all. A full-window page from Workspace settings.
//!
//! - [`AgentsPage`]: the page. A header (the heading "Agents", **Close**),
//!   a navigation list on the left (Pending approvals shows its count) and
//!   the chosen screen beside it.
//! - [`ConnectAgent`]: pick an agent from the catalogue, or a custom one by
//!   name and endpoint URL.
//! - [`Consent`]: the grant consent screen: who is asking, scopes with
//!   plain explanations, which channels, how long.
//! - [`ActivityFeed`]: what agents did, newest first, by agent.
//! - [`Approvals`]: actions waiting for a human: Approve or Deny.
//! - [`KillSwitch`]: stop every agent at once, or pause one.
//!
//! **Keys.** Tab goes from **Close** to the navigation (one tab stop: ↑ ↓,
//! Home, End and typing move, and the screen follows) and on into the
//! screen. Esc closes the page unless a control inside used it.
//!
//! The agents are invented ([`model`]): no real product or company.

mod activity;
mod approvals;
mod connect;
mod consent;
mod kill_switch;
pub mod model;
mod page;

pub use activity::ActivityFeed;
pub use approvals::Approvals;
pub use connect::{ConnectAgent, ConnectEvent};
pub use consent::{Consent, ConsentEvent};
pub use kill_switch::KillSwitch;
pub use model::{AgentInfo, Agents, Expiry, Scope};
pub use page::{AgentsEvent, AgentsPage};

use kizuna_ui_kit::screen::{Place, ScreenInfo};

const AREA: &str = "Agents (Phase 19)";

/// This crate's parts of the inventory (§6.3 "Agents (Phase 19)").
pub const SCREENS: [ScreenInfo; 5] = [
    ScreenInfo {
        id: "agents.connect",
        name: "Connect agent",
        area: AREA,
        place: Place::Page,
        covers: &["Connect agent"],
        path: "Workspace settings → Agents → Connect agent",
    },
    ScreenInfo {
        id: "agents.consent",
        name: "Grant consent screen",
        area: AREA,
        place: Place::Page,
        covers: &[
            "Grant consent screen",
            "Grant consent screen › scopes",
            "Grant consent screen › expiry",
        ],
        path: "Workspace settings → Agents → Connect agent → Continue",
    },
    ScreenInfo {
        id: "agents.activity",
        name: "Agent activity feed",
        area: AREA,
        place: Place::Page,
        covers: &["Agent activity feed"],
        path: "Workspace settings → Agents → Activity",
    },
    ScreenInfo {
        id: "agents.approvals",
        name: "Pending approvals",
        area: AREA,
        place: Place::Page,
        covers: &["Pending approvals"],
        path: "Workspace settings → Agents → Pending approvals",
    },
    ScreenInfo {
        id: "agents.kill-switch",
        name: "Kill switch",
        area: AREA,
        place: Place::Page,
        covers: &["Kill switch"],
        path: "Workspace settings → Agents → Kill switch",
    },
];

#[cfg(test)]
mod tests;
