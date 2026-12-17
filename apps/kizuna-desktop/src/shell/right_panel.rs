//! The right panel (docs/04 §9.5 "Right panel"): a complementary landmark named "Details",
//! headed "Details" with its close button (⌘. as well), where focus lands as it opens. What it will hold (the channel's
//! details, members, pins, a thread) comes with S9, S11 and S14; until then it says so.

use gpui::{Context, FocusHandle};
use kizuna_session::rendered;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{TitleKind, ToggleRightPanel, pane_header};
use kizuna_ui_kit::text::muted;

use super::names;

/// Its close button's name.
pub const CLOSE: &str = "Close details";

/// What the panel says until its screens are built.
pub const COMING_SOON: &str =
    "Channel details are coming soon: its topic, members, pinned messages and files.";

pub struct RightPanel {
    container: FocusHandle,
    close: FocusHandle,
}

impl RightPanel {
    /// The panel tracking `container` (its F6 region's), its close button taking focus
    /// through `close` (the shell's: focus goes there as the panel opens).
    pub const fn new(container: FocusHandle, close: FocusHandle) -> Self {
        Self { container, close }
    }
}

impl Render for RightPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::DETAILS_VIEW, cx);
        let s = cx.theme().space;
        let close = icon_button("details-close", Icon::X, CLOSE)
            .shortcut(names::TOGGLE_RIGHT_PANEL)
            .focusable(&self.close)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleRightPanel), cx));
        div()
            .id(names::DETAILS)
            .track_focus(&self.container)
            .role(Role::Complementary)
            .aria_label(SharedString::new_static(names::DETAILS_LABEL))
            .size_full()
            .flex()
            .flex_col()
            .child(
                pane_header("details-title", names::DETAILS_LABEL, 2)
                    .kind(TitleKind::Pane)
                    .child(close),
            )
            .child(div().p(s.s4_5).child(muted(COMING_SOON)))
    }
}
