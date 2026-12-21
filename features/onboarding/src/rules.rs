//! The newcomer's rules step (G26; `kizuna_client_view::onboarding::rules`): where the composer
//! would be while the person still has to agree to a screened workspace's rules. A toned panel
//! (docs/04 §9.8 *Card, panel and well*: accent, `shield`) saying what is asked, with Open
//! #rules and Agree to the rules under it; a failure under the panel (Try again when it may
//! help). The app shows it in the composer's place while [`RulesStepView::shown`] (it observes
//! the view: the step's every change redraws that place), and keeps it told where the person
//! is ([`RulesStepView::set_place`]).
//!
//! **Keys.** It is the composer region's stop while it shows (F6 lands on Agree); Tab walks
//! Open #rules, Agree. Agree waits for the server (a loader in it); then the composer is back,
//! "You can post in Tea Circle now." is said and [`RulesEvent::Agreed`] lets the host give
//! the composer the keys. One view per place a composer is (the main pane's, a thread's, a
//! new forum post's).

use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_client_view::onboarding::rules::{
    AGREE, Agreeing, RulesArgs, RulesModel, TITLE, agreed, fetch,
};
use kizuna_session::{ChannelId, Feed, Session, SessionEvent, WorkspaceId, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{callout, inline_error};

use crate::names::RULES_VIEW;

/// What the step asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesEvent {
    /// Open #rules: show that channel.
    OpenChannel(WorkspaceId, ChannelId),
    /// Agreed: the composer is back, and takes the keys.
    Agreed,
}

/// The step. Make it with `cx.new` and [`RulesStepView::new`]; keep it while the shell lives.
pub struct RulesStepView {
    session: Entity<Session>,
    feed: Feed<RulesModel>,
    agreeing: Agreeing,
    /// The workspace whose rules were agreed to, until the answer is said.
    agreed_in: Option<WorkspaceId>,
    agree: FocusHandle,
    open_rules: FocusHandle,
    retry: FocusHandle,
    /// The workspaces whose screening this view asked for (once each; the store keeps it and
    /// hears it change).
    asked: Vec<WorkspaceId>,
    _replies: Subscription,
}

impl EventEmitter<RulesEvent> for RulesStepView {}

fn feed(view: &mut RulesStepView) -> &mut Feed<RulesModel> {
    &mut view.feed
}

impl RulesStepView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let replies = cx.subscribe(&session, |v: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event
                && v.agreeing.answered(*id, result)
            {
                v.agreed(cx);
            }
        });
        let args = RulesArgs {
            workspace: None,
            channel: None,
        };
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            agreeing: Agreeing::default(),
            agreed_in: None,
            agree: stop(cx),
            open_rules: stop(cx),
            retry: stop(cx),
            asked: Vec::new(),
            _replies: replies,
        }
    }

    /// The person is in `workspace` at `channel` (none: no channel of a workspace open). The
    /// screening is asked for the first time a workspace is.
    pub fn set_place(
        &mut self,
        workspace: Option<WorkspaceId>,
        channel: Option<ChannelId>,
        cx: &mut Context<Self>,
    ) {
        let args = RulesArgs { workspace, channel };
        if *self.feed.memo().args() != args {
            self.feed.set_args(args, feed, cx);
        }
        if let Some(workspace) = workspace
            && !self.feed.model().known
            && !self.asked.contains(&workspace)
        {
            self.asked.push(workspace);
            self.session.update(cx, |s, cx| {
                s.handle(fetch(workspace), cx);
            });
        }
    }

    /// Whether the step shows (in the composer's place).
    #[must_use]
    pub fn shown(&self) -> bool {
        self.feed.model().step.is_some()
    }

    /// Where keys start: Agree.
    #[must_use]
    pub fn entry(&self) -> FocusHandle {
        self.agree.clone()
    }

    /// The model (tests).
    #[must_use]
    pub fn model(&self) -> &RulesModel {
        self.feed.model()
    }

    fn agree(&mut self, cx: &mut Context<Self>) {
        let Some(step) = self.feed.model().step.clone() else {
            return;
        };
        let Some(intent) = self.agreeing.intent(step.workspace) else {
            return;
        };
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.agreeing.sent(&outcome);
        self.agreed_in = Some(step.workspace);
        cx.notify();
    }

    /// The server agreed: said, and the composer comes back as the screening changes.
    fn agreed(&mut self, cx: &mut Context<Self>) {
        // The step is gone by now (the screening changed first): the workspace asked about.
        let name = self
            .agreed_in
            .take()
            .and_then(|w| self.session.read(cx).workspaces().get(w))
            .map(|w| w.name.clone())
            .unwrap_or_default();
        self.session
            .update(cx, |s, cx| s.announce(agreed(&name), false, cx));
        cx.emit(RulesEvent::Agreed);
        cx.notify();
    }
}

impl Render for RulesStepView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(RULES_VIEW, cx);
        let Some(step) = self.feed.model().step.clone() else {
            return div().id("rules-step").into_any_element();
        };
        let open = step.open_rules.clone().map(|(channel, words)| {
            let workspace = step.workspace;
            button("rules-open", words)
                .variant(ButtonStyle::Secondary)
                .icon(Icon::Hash)
                .focusable(&self.open_rules)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(RulesEvent::OpenChannel(workspace, channel));
                }))
        });
        let agree = button("rules-agree", AGREE)
            .variant(ButtonStyle::Primary)
            .focusable(&self.agree)
            .loading(self.agreeing.is_agreeing())
            .on_click(cx.listener(|v, _, _, cx| v.agree(cx)));
        let panel = callout("rules-step-panel", Tone::Accent, step.ask.clone()).icon(Icon::Shield);
        let failure = self.agreeing.error.as_ref().map(|f| {
            let line = inline_error("rules-failed", f.text.clone());
            if f.retry {
                line.focusable(&self.retry)
                    .on_retry(cx.listener(|v, _, _, cx| v.agree(cx)))
                    .into_any_element()
            } else {
                line.into_any_element()
            }
        });
        let space = cx.theme().space;
        div()
            .id("rules-step")
            .role(Role::Region)
            .aria_label(TITLE)
            .w_full()
            .flex()
            .flex_col()
            .gap(space.s2)
            .px(space.s4)
            .py(space.s3)
            .child(panel)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(space.s2)
                    .children(open)
                    .child(agree),
            )
            .children(failure)
            .into_any_element()
    }
}
