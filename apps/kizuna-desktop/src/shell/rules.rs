//! The newcomer's rules step in the composer's place (G26; `kizuna_feature_onboarding`'s
//! [`RulesStepView`]): while the open workspace screens newcomers and the person hasn't agreed
//! yet, the step shows where the composer would (the server refuses their posts until then),
//! and F6 lands on its Agree. Open #rules opens that channel. Once agreed, the composer is back
//! (its draft as it was).

use gpui::{AppContext as _, Context, Entity, Subscription};
use kizuna_feature_onboarding::{RulesEvent, RulesStepView};
use kizuna_session::Session;

use super::Shell;
use super::names::COMPOSER;
use super::nav::Place;

/// The step, and what the shell hears from it.
pub(super) struct Rules {
    pub view: Entity<RulesStepView>,
    _events: [Subscription; 2],
}

impl Rules {
    pub(super) fn new(session: Entity<Session>, cx: &mut Context<Shell>) -> Self {
        let view = cx.new(|cx| RulesStepView::new(session, cx));
        let asked = cx.subscribe(&view, |shell: &mut Shell, _, event: &RulesEvent, cx| {
            let RulesEvent::OpenChannel(workspace, channel) = *event;
            shell.nav.update(cx, |nav, cx| {
                if nav.workspace() != Some(workspace) {
                    nav.open_workspace(workspace, cx);
                }
                nav.open(Place::Channel(channel), cx);
            });
        });
        // Its every change may show or hide it: the composer's place follows.
        let changed = cx.observe(&view, |shell: &mut Shell, _, cx| {
            shell.follow_rules_entry(cx);
            cx.notify();
        });
        Self {
            view,
            _events: [asked, changed],
        }
    }
}

impl Shell {
    /// The step learns where the person is (the open workspace's channel; a DM has none).
    pub(super) fn follow_rules(&self, cx: &mut Context<Self>) {
        let (workspace, channel) = {
            let nav = self.nav.read(cx);
            match nav.place() {
                Some(Place::Channel(channel)) => (nav.workspace(), Some(channel)),
                _ => (None, None),
            }
        };
        self.rules
            .view
            .update(cx, |rules, cx| rules.set_place(workspace, channel, cx));
    }

    /// F6 into the composer's region lands on the step's Agree while it shows.
    fn follow_rules_entry(&mut self, cx: &mut Context<Self>) {
        let entry = if self.rules.view.read(cx).shown() {
            self.rules.view.read(cx).entry()
        } else {
            self.composer.read(cx).focus_handle(cx)
        };
        self.regions.set_entry(COMPOSER, &entry);
    }

    /// Whether the step stands in the composer's place now.
    pub(super) fn rules_shown(&self, cx: &gpui::App) -> bool {
        self.rules.view.read(cx).shown()
    }
}
