//! The Gallery's previews of the stat tile and the bar chart.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, Window, div};

use super::{BarChart, ChartBar, StatTile, bar_chart, stat_tile};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::registry::{Component, Scope, Status};

impl Component for StatTile {
    const NAME: &'static str = "Stat tile";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A number at a glance (docs/04 §9.8): its label small and \
        muted over its value, tabular, on a raised block; while it loads, a skeleton bar holds the \
        value's line. Heard as one group, \"Members: 1,284\".";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let tiles = div()
            .flex()
            .gap(theme.space.s3)
            .w(theme.size.dialog_md)
            .child(stat_tile("tile-members", "Members", "1,284"))
            .child(stat_tile("tile-channels", "Channels", "9"))
            .child(stat_tile("tile-messages", "Messages this week", "18,406"));
        let waiting = div()
            .flex()
            .gap(theme.space.s3)
            .w(theme.size.dialog_sm)
            .child(stat_tile("tile-waiting", "Members", "—"))
            .child(stat_tile("tile-loading", "Channels", "").loading(true));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .child(row("Known", [tiles], &theme))
            .child(row("Not known; still loading", [waiting], &theme))
            .into_any_element()
    }
}

impl Component for BarChart {
    const NAME: &'static str = "Bar chart";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One series of numbers as bars (docs/04 §9.8): accent \
        bars on a subtle baseline, each with its label and its number. It doesn't move. Screen \
        readers hear a table of the same numbers.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let bars = vec![
            ChartBar::new("Admin", 3, "3"),
            ChartBar::new("Moderator", 12, "12"),
            ChartBar::new("Member", 1_284, "1,284"),
        ];
        div()
            .w(theme.size.dialog_md)
            .child(row(
                "Members by role",
                [bar_chart(
                    "chart-roles",
                    "Members by role",
                    ("Role", "Members"),
                    bars,
                )],
                &theme,
            ))
            .into_any_element()
    }
}
