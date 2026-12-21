//! A workspace made or joined in this window landing focus on the sidebar's head (G134), and
//! an invite link opened from outside the app while the main view shows (G78): settings or a
//! workspace's settings close, every dialog, menu and overlay open in the window closes (the
//! kit's `dismiss_all`, so the join screen isn't left behind a modal), the main pane opens the join screen at the link's code
//! ([`super::main_pane::MainPane::open_link`]), and keys go there once it has mounted.

use gpui::{Context, Window};
use kizuna_client_view::onboarding::LinkOpened;

use super::Shell;

impl Shell {
    /// A workspace made or joined in this window opened (here, or in onboarding's last
    /// steps): focus goes to the sidebar's head, which names it (G134).
    pub fn arrived(&mut self, cx: &mut Context<Self>) {
        self.sidebar_rows.update(cx, |s, cx| s.arrived(cx));
    }

    /// Shows `link` in the join screen (Get started's while the person has no workspace, else
    /// Create a workspace's).
    pub fn open_link(&mut self, link: LinkOpened, window: &mut Window, cx: &mut Context<Self>) {
        kizuna_ui_kit::overlay::dismiss_all(window, cx);
        if self.panes.peek {
            self.set_peek(false, cx);
        }
        if self.right.read(cx).placement().is_over() {
            self.set_right_open(false, window, cx);
        }
        if self.settings.view().is_some() {
            self.close_settings(window, cx);
        }
        if self.admin.is_some() {
            self.close_admin(window, cx);
        }
        let main = self.column.read(cx).main().clone();
        main.update(cx, |pane, cx| pane.open_link(link, cx));
        // The page mounts as the place changes: keys go to its join screen after that.
        cx.defer_in(window, move |_, window, cx| {
            if let Some(focus) = main.read(cx).join_focus(cx) {
                window.focus(&focus, cx);
            }
        });
    }
}
