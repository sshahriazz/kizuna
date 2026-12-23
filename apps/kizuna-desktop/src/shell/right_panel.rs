//! The right panel (docs/04 §9.5 "Right panel"): a complementary landmark named "Details",
//! headed "Details" with its close button (⌘. as well), where focus lands as it opens, over the
//! open channel's details (S14's `DetailsPanel`, the channel feature's). The member list and a
//! full profile (S11), a thread (S9) and the pinned messages (S14) show in it in place of the
//! details (`people::RightContent`), each headed with its own title and close button, and the
//! landmark named after it ("Members", "Profile", "Pinned messages", "Thread", "New post").
//! What it shows stays as it is while the panel closes: the shell swaps it back to the details
//! only once the panel has closed.

use gpui::{AnyView, App, Context, Entity, FocusHandle};
use kizuna_client_view::inbox::Target;
use kizuna_feature_channels::DetailsPanel;
use kizuna_feature_threads::ThreadRef;
use kizuna_session::{Session, rendered};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::shell::{TitleKind, ToggleRightPanel, pane_header};

use super::composer_pane::composer_pane;
use super::gated::Gated;
use super::names;

/// Its close button's name.
pub const CLOSE: &str = "Close details";

pub struct RightPanel {
    container: FocusHandle,
    close: FocusHandle,
    /// What it shows in place of the details, if anything (S11's member list or profile, S9's
    /// thread).
    content: Option<AnyView>,
    /// The composer in that content, if it has one (a thread's, a new post's): files dropped
    /// on the panel go to it.
    composer: Option<Entity<Gated>>,
    /// The landmark's name: "Details", or the content's ("Members", "Thread").
    label: &'static str,
    /// The open channel's details, under the "Details" header.
    details: Entity<DetailsPanel>,
}

impl RightPanel {
    /// The panel tracking `container` (its F6 region's), its close button taking focus
    /// through `close` (the shell's: focus goes there as the panel opens).
    pub const fn new(
        container: FocusHandle,
        close: FocusHandle,
        details: Entity<DetailsPanel>,
    ) -> Self {
        Self {
            container,
            close,
            content: None,
            composer: None,
            label: names::DETAILS_LABEL,
            details,
        }
    }

    /// The landmark's name now: what it draws, also while the panel closes.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        self.label
    }

    /// Shows `content` (its own header and close button, focused through `close`) in place of
    /// the details, or the details again; the landmark is named `label` ("Details", "Members").
    /// `composer`: the one in it, if it has one.
    pub fn show(
        &mut self,
        content: Option<AnyView>,
        composer: Option<Entity<Gated>>,
        label: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.content = content;
        self.composer = composer;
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
            let panel = panel.child(content.clone());
            return match &self.composer {
                Some(gated) => {
                    let gated = gated.read(cx);
                    composer_pane(panel, gated.composer(), gated.rules_shown(cx), cx)
                }
                None => panel,
            };
        }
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
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll_area("details-scroll").child(self.details.clone())),
            )
    }
}

/// The thread `target` is in, if it is in one (an Inbox notification or an OS notification in a
/// thread), as the right panel opens it; its root is the engine's, if it knows the thread
/// (opened, listed, or looked up for the notification: `Engine::thread`, G13; or its root is
/// loaded, with its thread line).
pub(super) fn thread_of(target: Target, session: &Entity<Session>, cx: &App) -> Option<ThreadRef> {
    let Target::Thread {
        workspace,
        parent,
        thread,
    } = target
    else {
        return None;
    };
    let engine = session.read(cx).engine();
    let root = match engine.thread(thread) {
        Some(known) => known.root,
        None => engine.messages().thread_root(thread),
    };
    Some(ThreadRef {
        thread,
        channel: parent,
        root,
        workspace,
    })
}
