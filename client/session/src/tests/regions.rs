//! Fixture regions for the render-count tests (C2.4), standing in for v2's
//! screens: small view models, each read by topic, drawn by a [`Region`]
//! that counts its renders, and cached side by side under a thin [`Root`].

use std::collections::BTreeMap;

use gpui::{
    AnyView, Context, IntoElement, ParentElement as _, Render, StyleRefinement, Styled as _,
    Window, div, px,
};
use kizuna_client_view::ViewModel;

use super::*;

/// The message pane's stand-in: the ids of a channel's messages.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PaneModel(pub(super) Vec<MessageId>);

impl ViewModel for PaneModel {
    type Args = ChannelId;

    fn topics(_: &Engine, channel: &ChannelId) -> Vec<Topic> {
        vec![Topic::Messages(*channel)]
    }

    fn build(engine: &Engine, channel: &ChannelId) -> Self {
        Self(
            engine
                .messages()
                .get(*channel)
                .iter()
                .map(|m| m.id)
                .collect(),
        )
    }
}

/// A profile card's stand-in: one person's name.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct NameModel(pub(super) String);

impl ViewModel for NameModel {
    type Args = PersonId;

    fn topics(_: &Engine, _: &PersonId) -> Vec<Topic> {
        vec![Topic::People]
    }

    fn build(engine: &Engine, person: &PersonId) -> Self {
        Self(engine.people().name(*person))
    }
}

/// The status bar's stand-in: the connection (with its round trip).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct StatusModel(Status);

impl ViewModel for StatusModel {
    type Args = ();

    fn topics(_: &Engine, _: &()) -> Vec<Topic> {
        vec![Topic::Connection]
    }

    fn build(engine: &Engine, _: &()) -> Self {
        Self(engine.status())
    }
}

/// The "Slow down" countdown's stand-in: the seconds shown, at the time in
/// its arguments (no clock reads in `build`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CountdownModel(pub(super) Option<u64>);

impl ViewModel for CountdownModel {
    type Args = Moment;

    fn topics(_: &Engine, _: &Moment) -> Vec<Topic> {
        vec![Topic::SlowDown]
    }

    fn build(engine: &Engine, now: &Moment) -> Self {
        Self(engine.slow_down(*now).map(seconds))
    }
}

/// The countdown's arguments are the time: brought up to date.
pub(super) fn retime(now: &mut Moment, at: Moment) {
    *now = at;
}

/// A region: draws its model, counting its renders under its name.
pub(super) struct Region<M: ViewModel> {
    name: &'static str,
    pub(super) feed: Feed<M>,
}

impl<M: ViewModel> Region<M> {
    pub(super) fn new(
        name: &'static str,
        session: &Entity<Session>,
        args: M::Args,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            name,
            feed: Feed::new(session, args, Self::feed, cx),
        }
    }

    /// A region whose model's arguments carry the time.
    pub(super) fn timed(
        name: &'static str,
        session: &Entity<Session>,
        args: M::Args,
        retime: Retime<M>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            name,
            feed: Feed::new_timed(session, args, retime, Self::feed, cx),
        }
    }

    pub(super) fn feed(this: &mut Self) -> &mut Feed<M> {
        &mut this.feed
    }
}

impl<M: ViewModel> Render for Region<M> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(self.name, cx);
        div().size_full().child(format!("{:?}", self.feed.model()))
    }
}

/// The thin parent: every region cached beside the others.
pub(super) struct Root {
    pub(super) regions: Vec<AnyView>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered("root", cx);
        div().size(px(400.)).children(
            self.regions
                .iter()
                .map(|r| r.clone().cached(StyleRefinement::default().size(px(100.)))),
        )
    }
}

/// The renders a test expects, as [`RenderCounts::since`] gives them.
pub(super) fn renders(pairs: &[(&'static str, u64)]) -> BTreeMap<&'static str, u64> {
    pairs.iter().copied().collect()
}
