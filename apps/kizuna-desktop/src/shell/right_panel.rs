//! The right panel (docs/04 §9.5 "Right panel"): a complementary landmark named "Details",
//! headed "Details" with its close button (⌘. as well), where focus lands as it opens. What it will hold (the channel's
//! details, members, pins, a thread) comes with S9, S11 and S14; until then it says so.
//! The member list and a full profile (S11), and a thread (S9), show in it in place of the
//! details (`people::RightContent`), each headed with its own title and close button; while a
//! thread shows, the landmark is named "Thread" (its pane's title).

use gpui::{AnyView, Context, FocusHandle};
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
    /// What it shows in place of the details, if anything (S11's member list or profile, S9's
    /// thread).
    content: Option<AnyView>,
    /// The landmark's name: "Details", or the content's ("Thread").
    label: &'static str,
}

impl RightPanel {
    /// The panel tracking `container` (its F6 region's), its close button taking focus
    /// through `close` (the shell's: focus goes there as the panel opens).
    pub const fn new(container: FocusHandle, close: FocusHandle) -> Self {
        Self {
            container,
            close,
            content: None,
            label: names::DETAILS_LABEL,
        }
    }

    /// Shows `content` (its own header and close button, focused through `close`) in place of
    /// the details, or the details again; the landmark is named `label` ("Details", "Thread").
    pub fn show(&mut self, content: Option<AnyView>, label: &'static str, cx: &mut Context<Self>) {
        self.content = content;
        self.label = label;
        cx.notify();
    }
}

impl Render for RightPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::DETAILS_VIEW, cx);
        let panel = div()
            .id(names::DETAILS)
            .track_focus(&self.container)
            .role(Role::Complementary)
            .aria_label(SharedString::new_static(self.label))
            .size_full()
            .flex()
            .flex_col();
        if let Some(content) = &self.content {
            return panel.child(content.clone());
        }
        let s = cx.theme().space;
        let close = icon_button("details-close", Icon::X, CLOSE)
            .shortcut(names::TOGGLE_RIGHT_PANEL)
            .focusable(&self.close)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleRightPanel), cx));
        panel
            .child(
                pane_header("details-title", names::DETAILS_LABEL, 2)
                    .kind(TitleKind::Pane)
                    .child(close),
            )
            .child(div().p(s.s4_5).child(muted(COMING_SOON)))
    }
}
