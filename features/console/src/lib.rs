//! The System Console (slice 1.10, §6.3 "System Console (operators)"): the
//! live view of the server for operators, a full-window page over the
//! shell.
//!
//! - [`SystemConsole`]: the page. A header (the heading, the environment
//!   it is connected to, **Close**), a navigation list on the left and the
//!   chosen screen beside it.
//! - [`Supervision`]: the supervision tree, live: status, restart counters
//!   and mailbox depth of every supervisor and process.
//! - [`Nodes`]: the cluster's nodes and which node each channel lives on.
//! - [`EventTail`]: a live tail of server events, filtered by level and text.
//! - [`Metrics`]: sparklines of the main numbers over a chosen range.
//! - [`Chaos`]: fault experiments, in development and staging only.
//!
//! **Live.** The page has one clock that ticks every second
//! (`cx.background_executor().timer`); the live screens move with it, each
//! deterministically, so tests advance the clock and know what they see.
//!
//! **Keys.** Tab goes from **Close** to the navigation (one tab stop: ↑ ↓,
//! Home, End and typing move, and the screen follows) and on into the
//! screen. Esc closes the page unless a control inside used it.
//!
//! Everything is mock data (`mock`): invented, never a real server.

mod chaos;
mod events;
mod live;
mod metrics;
mod mock;
mod nodes;
mod page;
mod supervision;

pub use chaos::{Chaos, EXPERIMENTS, Experiment};
pub use events::{EventTail, Level, ServerEvent};
pub use live::{Environment, TICK};
pub use metrics::{Metric, Metrics, Range};
pub use nodes::{NodeStatus, Nodes};
pub use page::{ConsoleEvent, SystemConsole};
pub use supervision::{ProcStatus, Supervision};

use kizuna_ui_kit::screen::{Place, ScreenInfo};

const AREA: &str = "System Console (operators)";

/// This crate's parts of the inventory (§6.3 "System Console (operators)").
pub const SCREENS: [ScreenInfo; 5] = [
    ScreenInfo {
        id: "console.supervision",
        name: "Supervision tree",
        area: AREA,
        place: Place::Page,
        covers: &[
            "Supervision tree",
            "Supervision tree › live",
            "Supervision tree › restart counters",
            "Supervision tree › mailbox depth",
        ],
        path: "Your menu → System Console → Supervision tree",
    },
    ScreenInfo {
        id: "console.nodes",
        name: "Nodes and channel placement",
        area: AREA,
        place: Place::Page,
        covers: &["Nodes and channel placement"],
        path: "Your menu → System Console → Nodes and placement",
    },
    ScreenInfo {
        id: "console.events",
        name: "Event tail",
        area: AREA,
        place: Place::Page,
        covers: &["Event tail"],
        path: "Your menu → System Console → Event tail",
    },
    ScreenInfo {
        id: "console.metrics",
        name: "Metrics sparklines",
        area: AREA,
        place: Place::Page,
        covers: &["Metrics sparklines"],
        path: "Your menu → System Console → Metrics",
    },
    ScreenInfo {
        id: "console.chaos",
        name: "Chaos controls",
        area: AREA,
        place: Place::Page,
        covers: &["Chaos controls", "Chaos controls › dev/staging only"],
        path: "Your menu → System Console → Chaos controls",
    },
];

/// "1,284".
#[must_use]
pub(crate) fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// Seconds as "0:07", "4:05", "1:02:03".
#[must_use]
pub(crate) fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests;
