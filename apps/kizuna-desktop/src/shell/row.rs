//! The panes the shell arranges after the rail (docs/04 §5.1): the sidebar, the main pane
//! (the column over the composer) and the right panel, with their splitters. Settings (S17)
//! stands in for all three while open, and a workspace's settings (S18) the same.

use std::sync::Arc;

use gpui::{Context, StyleRefinement, px};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{Arrangement, Edge, Placement, splitter};

use super::Shell;
use super::names::{self, MAIN};

impl Shell {
    /// The sidebar, the main pane (the column over the composer) and the right panel, with
    /// their splitters, after the rail in `row`.
    pub(super) fn panes(
        &mut self,
        mut row: Div,
        a: &Arrangement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = Arc::clone(cx.theme());
        let l = &theme.layout;
        let this = cx.weak_entity();
        row = row.child(self.sidebar.clone());
        if a.sidebar_splitter {
            let docked = match a.sidebar {
                Placement::Docked(w) => Some(w),
                _ => None,
            };
            let this = this.clone();
            row = row.child(
                splitter(
                    "sidebar-splitter",
                    names::SIDEBAR_WIDTH,
                    &self.sidebar_splitter,
                    Edge::Right,
                    docked,
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| shell.resize_sidebar(w, cx))
                            .ok();
                    },
                )
                .collapsible(self.panes.sizes.sidebar_width(l)),
            );
        }
        // The slot is the shell's (uncached), so the main pane's bounds are measured here. The
        // composer goes under the column, at the height it measured (drawn uncached until it
        // has).
        let composer = self.composer.read(cx);
        let composer = composer.channel().is_some().then(|| {
            let height = composer.height();
            if height > px(0.) {
                a11y::cached(
                    self.composer.clone(),
                    StyleRefinement::default().flex_none().w_full().h(height),
                    window,
                )
            } else {
                div()
                    .flex_none()
                    .w_full()
                    .child(self.composer.clone())
                    .into_any_element()
            }
        });
        row = row.child(
            div()
                .id(MAIN)
                .debug_selector(|| MAIN.into())
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(a11y::cached(
                    self.column.clone(),
                    StyleRefinement::default().flex_1().min_h_0().w_full(),
                    window,
                ))
                .children(composer),
        );
        if let Placement::Docked(w) = a.right {
            row = row.child(
                splitter(
                    "right-splitter",
                    names::DETAILS_WIDTH,
                    &self.right_splitter,
                    Edge::Left,
                    Some(w),
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| shell.resize_right(w, cx)).ok();
                    },
                )
                .panel(l),
            );
        }
        row = row.child(self.right.clone());
        row
    }
}
