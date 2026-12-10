//! The expandable row's Gallery page: audit-log rows collapsed and expanded, the launch
//! screen's "Details" both ways, and a disabled row. Each live row opens and shuts on a press.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Entity, FocusHandle, IntoElement as _, ParentElement as _, Styled as _,
    Window, div,
};

use super::{ExpandableRow, expandable_row};
use crate::ActiveTheme as _;
use crate::registry::{Component, Scope, Status};
use crate::text::mono;
use crate::traits::{Clickable as _, Disableable as _};

/// The rows that open and shut.
const ROWS: usize = 4;

/// Which rows are open, and their Tab stops.
struct Bench {
    open: [bool; ROWS],
    focus: Vec<FocusHandle>,
}

/// Row `i`, opening and shutting on a press.
fn live(
    i: usize,
    label: &'static str,
    bench: &Entity<Bench>,
    open: bool,
    focus: &FocusHandle,
) -> ExpandableRow {
    let bench = bench.clone();
    expandable_row(("expandable-row-preview", i), label)
        .expanded(open)
        .focusable(focus)
        .on_click(move |_, _, cx| {
            bench.update(cx, |b, cx| {
                b.open[i] = !b.open[i];
                cx.notify();
            });
        })
}

/// Lines of a well, each heard on its own.
fn lines(row: usize, said: &[&'static str]) -> Vec<AnyElement> {
    said.iter()
        .enumerate()
        .map(|(i, line)| {
            mono(*line)
                .readable(("expandable-row-preview-line", row * 10 + i))
                .into_any_element()
        })
        .collect()
}

impl Component for ExpandableRow {
    const NAME: &'static str = "Expandable row";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A tall row whose details open under it in a well \
        (docs/04 §9.4): a button heard as collapsed or expanded, its chevron turned while \
        collapsed. The audit log's and agent activity's rows, and the launch screen's \
        \"Details\", which says \"Fewer details\" while open.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let bench = window.use_keyed_state("expandable-row-preview", cx, |_, cx| Bench {
            open: [false, true, false, true],
            focus: (0..ROWS)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
        });
        let (open, focus) = {
            let b = bench.read(cx);
            (b.open, b.focus.clone())
        };
        let theme = Arc::clone(cx.theme());
        let audit = |i: usize, label: &'static str, detail: &'static str, said: &[&'static str]| {
            live(i, label, &bench, open[i], &focus[i])
                .detail(detail)
                .children(lines(i, said))
        };
        let launch = |i: usize| {
            live(i, "Details", &bench, open[i], &focus[i])
                .fewer("Fewer details")
                .children(lines(
                    i,
                    &[
                        "Restore your session: done in 4 ms",
                        "Connect to the server: waiting, 6.2 s so far",
                    ],
                ))
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s3)
            .w_full()
            .max_w(theme.layout.reading_max)
            .child(audit(
                0,
                "Signed in from a new device",
                "Ada Lovelace, today at 09:41",
                &["Kizuna 0.2.0 on macOS 15", "From 192.0.2.10"],
            ))
            .child(audit(
                1,
                "Renamed the workspace",
                "Grace Hopper, yesterday at 17:05",
                &["From \"Core\" to \"Kizuna Core\""],
            ))
            .child(launch(2))
            .child(launch(3))
            .child(
                expandable_row("expandable-row-preview-disabled", "Exported the audit log")
                    .detail("Kept for 30 days")
                    .disabled(true),
            )
            .into_any_element()
    }
}
