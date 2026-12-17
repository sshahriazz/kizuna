//! The typing line under the list (docs/04 §9.6 "Typing indicator"): its own small view, so the
//! dots' loop redraws only it, and its height always kept, so the list never moves.

use gpui::{Context, Entity, IntoElement, Render, SharedString, Window};
use kizuna_client_view::channel::{TypingArgs, TypingModel, TypingPiece};
use kizuna_session::{ChannelId, Feed, Moment, Session, rendered};
use kizuna_ui_kit::message::typing_line;

use crate::names::TYPING_VIEW;

/// Who else is typing in a channel.
pub struct TypingView {
    feed: Feed<TypingModel>,
    /// The model's pieces as last drawn, and as the kit takes them: made again only when they
    /// change, not each frame of the dots' loop.
    shown: (Vec<TypingPiece>, Vec<(SharedString, bool)>),
}

fn feed(view: &mut TypingView) -> &mut Feed<TypingModel> {
    &mut view.feed
}

fn retime(args: &mut TypingArgs, now: Moment) {
    args.now = now;
}

impl TypingView {
    pub fn new(session: &Entity<Session>, channel: ChannelId, cx: &mut Context<Self>) -> Self {
        let args = TypingArgs {
            channel,
            now: Moment::ZERO,
        };
        Self {
            feed: Feed::new_timed(session, args, retime, feed, cx),
            shown: (Vec::new(), Vec::new()),
        }
    }

    /// What the line says now (`None`: nobody else is typing).
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.feed.model().text.as_deref()
    }
}

impl Render for TypingView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(TYPING_VIEW, cx);
        // The names apart from the words: the kit sets them in the name weight.
        let pieces = &self.feed.model().pieces;
        if *pieces != self.shown.0 {
            self.shown = (
                pieces.clone(),
                pieces
                    .iter()
                    .map(|p| (SharedString::from(p.text.clone()), p.name))
                    .collect(),
            );
        }
        typing_line("typing", self.shown.1.clone())
    }
}
