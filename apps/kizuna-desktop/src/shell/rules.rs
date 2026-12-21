//! The newcomer's rules step in the composer's place (G26; `kizuna_feature_onboarding`'s
//! [`RulesStepView`]): while the open workspace screens newcomers and the person hasn't agreed
//! yet, the step shows where the composer would (the server refuses their posts until then),
//! and F6 lands on its Agree. Open #rules opens that channel. Once agreed, the composer is back
//! (its draft as it was) and takes the keys. A thread's and a new post's composers have their
//! own step ([`super::gated::Gated`]).
//!
//! The server refusing a post (`AGREE_FIRST`) or a reaction (`CANNOT_REACT`) anywhere in the
//! window asks for the open workspace's screening again, so the step shows if that is why,
//! instead of a failed send alone.

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use kizuna_client_view::onboarding::rules::{fetch, refused_for_rules};
use kizuna_feature_onboarding::{RulesEvent, RulesStepView};
use kizuna_session::{ChannelId, Session, SessionEvent, WorkspaceId};

use super::Shell;
use super::names::COMPOSER;
use super::nav::{Nav, Place};

/// The step, and what the shell hears from it.
pub(super) struct Rules {
    pub view: Entity<RulesStepView>,
    /// Agreed: the composer takes the keys as it is drawn again.
    pub focus_composer: bool,
    _events: [Subscription; 3],
}

/// Open #rules: `channel` of `workspace` opens.
pub(super) fn open_rules(
    nav: &Entity<Nav>,
    workspace: WorkspaceId,
    channel: ChannelId,
    cx: &mut App,
) {
    nav.update(cx, |nav, cx| {
        if nav.workspace() != Some(workspace) {
            nav.open_workspace(workspace, cx);
        }
        nav.open(Place::Channel(channel), cx);
    });
}

impl Rules {
    pub(super) fn new(session: Entity<Session>, cx: &mut Context<Shell>) -> Self {
        let view = cx.new(|cx| RulesStepView::new(session.clone(), cx));
        let asked = cx.subscribe(
            &view,
            |shell: &mut Shell, _, event: &RulesEvent, cx| match *event {
                RulesEvent::OpenChannel(workspace, channel) => {
                    open_rules(&shell.nav, workspace, channel, cx);
                }
                RulesEvent::Agreed => {
                    shell.rules.focus_composer = true;
                    cx.notify();
                }
            },
        );
        let refused = cx.subscribe(&session, |shell: &mut Shell, session, event, cx| {
            if let SessionEvent::Reply(_, result) = event
                && refused_for_rules(result)
                && let Some(workspace) = shell.nav.read(cx).workspace()
            {
                session.update(cx, |s, cx| {
                    s.handle(fetch(workspace), cx);
                });
            }
        });
        // Its every change may show or hide it: the composer's place follows.
        let changed = cx.observe(&view, |shell: &mut Shell, _, cx| {
            shell.follow_rules_entry(cx);
            cx.notify();
        });
        Self {
            view,
            focus_composer: false,
            _events: [asked, changed, refused],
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
