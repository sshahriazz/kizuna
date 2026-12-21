//! The typing line under the list (docs/04 §9.6 "Typing indicator"): its own small view, so the
//! dots' loop and its fade redraw only it, and its height always kept, so the list never moves.
//! It fades in as someone starts typing and out, with their last words, as they stop (§7.3 row
//! 37); one already showing as the conversation opens is there at once.

use gpui::{Context, Entity, IntoElement, Render, SharedString, Window};
use kizuna_client_view::channel::{TypingArgs, TypingModel, TypingPiece};
use kizuna_session::{ChannelId, Feed, Moment, Session, rendered};
use kizuna_ui_kit::message::typing_line;
use kizuna_ui_kit::motion::Presence;

use crate::names::TYPING_VIEW;

/// Who else is typing in a channel.
pub struct TypingView {
    feed: Feed<TypingModel>,
    /// The model's pieces as last drawn, and as the kit takes them: made again only when they
    /// change, not each frame of the dots' loop. Nobody typing keeps the last words, for the
    /// fade out.
    shown: (Vec<TypingPiece>, Vec<(SharedString, bool)>),
    /// The line's fade.
    fade: Presence,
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
            fade: Presence::settled(),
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
        let typing = !pieces.is_empty();
        if typing && *pieces != self.shown.0 {
            self.shown = (
                pieces.clone(),
                pieces
                    .iter()
                    .map(|p| (SharedString::from(p.text.clone()), p.name))
                    .collect(),
            );
        }
        typing_line("typing", self.shown.1.clone()).fades(&self.fade, typing)
    }
}
