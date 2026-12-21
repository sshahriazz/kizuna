//! Invite links handed to the app (G78, [`crate::opened`]): the window comes forward and the
//! join screen opens at the link's code: onboarding's (signed out, or in its last steps), else
//! the main view's (Get started's, or Create a workspace's). A link handed while the app
//! launches, or while "Update required" shows, waits for the next screen.

use gpui::{Context, Window};
use kizuna_client_view::onboarding::link::route;

use super::{AppView, Stage};

impl AppView {
    /// Links handed to the app: the last invite link among them opens (anything else only
    /// brings the window forward).
    pub fn open_urls(&mut self, urls: &[String], window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        let base = self.session.read(cx).base_url().map(str::to_owned);
        let Some(link) = urls
            .iter()
            .rev()
            .find_map(|url| route(url, base.as_deref(), crate::opened::scheme()))
        else {
            return;
        };
        self.link = Some(link);
        self.give_link(window, cx);
    }

    /// The link waiting, to the screen showing, if it can take it.
    pub(super) fn give_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.link.take() else {
            return;
        };
        match &self.stage {
            Stage::Launch(_) | Stage::Update(_) => self.link = Some(link),
            Stage::Onboarding(onboarding) => {
                let onboarding = onboarding.clone();
                let kept = link.clone();
                if !onboarding.update(cx, |o, cx| o.open_link(link, window, cx)) {
                    self.link = Some(kept);
                }
            }
            Stage::Main(shell) => {
                let shell = shell.clone();
                shell.update(cx, |s, cx| s.open_link(link, window, cx));
            }
        }
    }
}
