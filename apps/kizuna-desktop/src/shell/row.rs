//! The panes the shell arranges after the rail (docs/04 §5.1): the sidebar, the main pane
//! (the column over the composer) and the right panel, with their splitters. Settings (S17)
//! stands in for all three while open, and a workspace's settings (S18) the same.
//!
//! A splitter draws its line only while its pane is at rest; while the pane opens or closes,
//! the pane draws its moving edge in that place (`Pane::settled`, §7.3 rows 1–4).
//!
//! The main column, and the views between it and the message list, are thin and uncached
//! (docs/04 §7.3 "Row"): GPUI draws every cached view inside a cached view that draws again, so
//! a message row's motion would otherwise redraw the header, the list and every visible row
//! each frame. Uncached, they draw again each frame (they only arrange), and the rows, the
//! header, the typing line and the composer are reused from their caches.

use std::sync::Arc;

use gpui::{Context, StyleRefinement, px};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{Arrangement, Edge, Placement, splitter};

use super::Shell;
use super::composer_pane::composer_pane;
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
                .collapsible(self.panes.sizes.sidebar_width(l))
                .line(self.sidebar.read(cx).settled()),
            );
        }
        // The slot is the shell's (uncached), so the main pane's bounds are measured here. The
        // composer goes under the column, at the height it measured (drawn uncached until it
        // has).
        // Just agreed to the rules: the composer is back, and takes the keys.
        if self.rules.focus_composer && !self.rules_shown(cx) {
            self.rules.focus_composer = false;
            self.composer.update(cx, |c, cx| c.focus(window, cx));
        }
        let composer = self.composer.read(cx);
        // A newcomer who hasn't agreed to the rules yet: the step in its place (G26).
        let rules = (composer.channel().is_some() && self.rules_shown(cx))
            .then(|| div().flex_none().w_full().child(self.rules.view.clone()));
        let composer = (composer.channel().is_some() && rules.is_none()).then(|| {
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
        let step = rules.is_some();
        let main = div()
            .id(MAIN)
            .debug_selector(|| MAIN.into())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            // Thin: drawn each frame, its regions reused (see the module's note).
            .child(div().flex_1().min_h_0().w_full().child(self.column.clone()))
            .children(rules)
            .children(composer);
        row = row.child(composer_pane(main, &self.composer, step, cx));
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
                .panel(l)
                .line(self.right.read(cx).settled()),
            );
        }
        // Closing, it keeps the splitter's slot itself until it has gone.
        row = row.child(self.right.clone());
        row
    }
}
