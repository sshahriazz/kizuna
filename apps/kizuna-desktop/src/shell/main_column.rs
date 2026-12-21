//! The main area (docs/04 §9.5): the connection banner across its top ("under the title bar,
//! across the main area", pushing the content down, never covering it), then the channel
//! header, then the content. A main landmark, and the main F6 region.
//!
//! A thin view of the shell's that only arranges, drawn uncached, and so is the main pane in it
//! (`shell/row.rs` says why): the header is its cached region. The banner inside it is not
//! cached (its height comes from its content and motion), so the banner going or coming moves
//! the header and the content, which then draw again; a round trip, which the banner doesn't
//! show, redraws none of them.

use gpui::{Entity, FocusHandle, StyleRefinement};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::WindowClass;

use super::banner::Banner;
use super::header::Header;
use super::main_pane::MainPane;
use super::names;

pub struct MainColumn {
    container: FocusHandle,
    banner: Entity<Banner>,
    header: Entity<Header>,
    main: Entity<MainPane>,
}

impl MainColumn {
    pub const fn new(
        container: FocusHandle,
        banner: Entity<Banner>,
        header: Entity<Header>,
        main: Entity<MainPane>,
    ) -> Self {
        Self {
            container,
            banner,
            header,
            main,
        }
    }

    /// The main pane.
    pub const fn main(&self) -> &Entity<MainPane> {
        &self.main
    }
}

impl Render for MainColumn {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header_h = cx.theme().pane_header(WindowClass::of(window, cx));
        div()
            .id("main-column")
            .track_focus(&self.container)
            .role(Role::Main)
            .aria_label(SharedString::new_static(names::MAIN_LABEL))
            .size_full()
            .flex()
            .flex_col()
            .child(self.banner.clone())
            .child(a11y::cached(
                self.header.clone(),
                StyleRefinement::default().flex_none().w_full().h(header_h),
                window,
            ))
            // Thin: the screen in it is the cached part, or the message list's rows are.
            .child(div().flex_1().min_h_0().w_full().child(self.main.clone()))
    }
}
