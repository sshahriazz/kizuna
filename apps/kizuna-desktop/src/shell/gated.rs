//! A thread's or a new forum post's composer, with the newcomer's rules step in its place
//! while the person still has to agree to the workspace's rules (G26; the main pane's is
//! [`super::rules`]). The step is its own [`RulesStepView`], told the workspace and channel
//! the composer writes to; Open #rules opens that channel in the main pane; once agreed the
//! composer is back (its draft as it was) and takes the keys.
//!
//! The panels hold it as their composer view; [`composer_of`] finds the composer in it.

use gpui::{AnyView, App, AppContext as _, Context, Entity, Subscription};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_onboarding::{RulesEvent, RulesStepView};
use kizuna_session::{ChannelId, Session, WorkspaceId};
use kizuna_ui_kit::prelude::*;

use super::nav::Nav;
use super::rules::open_rules;

/// A composer, or the rules step in its place.
pub struct Gated {
    composer: Entity<ComposerView>,
    rules: Entity<RulesStepView>,
    /// Agreed: the composer takes the keys as it is drawn again.
    focus_composer: bool,
    _events: [Subscription; 2],
}

impl Gated {
    /// `composer`, writing to `channel` of `workspace` (none: a DM's, never screened).
    pub(super) fn new(
        composer: Entity<ComposerView>,
        session: Entity<Session>,
        nav: Entity<Nav>,
        place: (Option<WorkspaceId>, ChannelId),
        cx: &mut Context<Self>,
    ) -> Self {
        let rules = cx.new(|cx| {
            let mut rules = RulesStepView::new(session, cx);
            rules.set_place(place.0, place.0.map(|_| place.1), cx);
            rules
        });
        let asked = cx.subscribe(&rules, move |gated: &mut Self, _, event, cx| match *event {
            RulesEvent::OpenChannel(workspace, channel) => {
                open_rules(&nav, workspace, channel, cx);
            }
            RulesEvent::Agreed => {
                gated.focus_composer = true;
                cx.notify();
            }
        });
        // The step showing or going changes what is drawn here.
        let changed = cx.observe(&rules, |_, _, cx| cx.notify());
        Self {
            composer,
            rules,
            focus_composer: false,
            _events: [asked, changed],
        }
    }

    /// The composer, shown or not.
    #[must_use]
    pub const fn composer(&self) -> &Entity<ComposerView> {
        &self.composer
    }

    /// The rules step.
    #[must_use]
    pub const fn rules(&self) -> &Entity<RulesStepView> {
        &self.rules
    }

    /// Whether the rules step stands in the composer's place.
    #[must_use]
    pub fn rules_shown(&self, cx: &App) -> bool {
        self.rules.read(cx).shown()
    }

    /// Where keys go into `gated`: the composer's field, or the step's Agree.
    pub fn focus_in(gated: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let (rules, composer) = {
            let g = gated.read(cx);
            (g.rules.clone(), g.composer.clone())
        };
        if rules.read(cx).shown() {
            let agree = rules.read(cx).entry();
            window.focus(&agree, cx);
        } else {
            composer.update(cx, |c, cx| c.focus(window, cx));
        }
    }

    /// Its height as the panel lays it out: the composer's measured height, or zero while the
    /// step shows (drawn uncached at its own height then).
    #[must_use]
    pub fn height(&self, cx: &App) -> Pixels {
        if self.rules_shown(cx) {
            Pixels::ZERO
        } else {
            self.composer.read(cx).height()
        }
    }
}

impl Render for Gated {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.rules_shown(cx) {
            return div().w_full().child(self.rules.clone()).into_any_element();
        }
        if self.focus_composer {
            self.focus_composer = false;
            self.composer.update(cx, |c, cx| c.focus(window, cx));
        }
        div()
            .w_full()
            .child(self.composer.clone())
            .into_any_element()
    }
}

/// The composer in a panel's composer view: a [`Gated`] one, or a bare [`ComposerView`].
#[must_use]
pub fn composer_of(view: &AnyView, cx: &App) -> Option<Entity<ComposerView>> {
    match view.clone().downcast::<Gated>() {
        Ok(gated) => Some(gated.read(cx).composer().clone()),
        Err(view) => view.downcast::<ComposerView>().ok(),
    }
}
