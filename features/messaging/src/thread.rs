//! Threads in the channel screen (docs/04 §9.6 "Thread summary", 9.3):
//!
//! - A thread summary pressed asks the host to open its thread
//!   ([`crate::ChannelEvent::OpenThread`]).
//! - [`ChannelScreen::replies`]: the screen on a thread's own channel, for the thread panel. Its
//!   root message is drawn over the list (its channel's row, read where it was written; reacting
//!   to it reacts there), with the row's toolbar, menu and keys as any message in a list
//!   (`root`); the list is named "Replies", and an empty thread says "No replies yet". It never tells the engine it is viewed (the main pane's channel keeps its "New
//!   messages" divider); it marks the replies read as they show at the newest, as any channel.

use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement as _, Styled as _, Window, div,
};
use kizuna_client_view::threads::{PanelArgs, RootModel, ThreadRef, words};
use kizuna_client_view::{Memo, ViewModel as _};
use kizuna_session::{ChannelId, MessageId, Session, Topic};
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::virtual_list::while_drawing;

use crate::clock::Clock;
use crate::rows::{self, Acts, RowCache};
use crate::screen::{ChannelEvent, ChannelScreen};

/// A replies screen's thread and its root.
pub(crate) struct Replies {
    pub open: ThreadRef,
    pub root: Memo<RootModel>,
    /// The root's row, put together once (as the list's rows are).
    pub prepared: RowCache,
    /// The root's own place: its focus, hover and where it drew (`root`).
    pub place: crate::root::RootPlace,
}

impl ChannelScreen {
    /// The replies of thread `open`, for the thread panel; open the thread in the engine first
    /// (`ConversationIntent::OpenThread`), so its window loads beside the open channel.
    pub fn replies(session: Entity<Session>, open: ThreadRef, cx: &mut Context<Self>) -> Self {
        let clock = Clock::current(cx);
        let args = PanelArgs {
            open,
            // The root reads no post head (the panel's header does).
            post: None,
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let root = Memo::new(session.read(cx).engine(), args);
        Self::make(
            session,
            open.thread,
            open.workspace,
            Some(Replies {
                open,
                root,
                prepared: RowCache::default(),
                place: crate::root::RootPlace::new(cx),
            }),
            cx,
        )
    }

    /// The thread it shows the replies of, if it does.
    #[must_use]
    pub fn thread(&self) -> Option<ThreadRef> {
        self.replies.as_ref().map(|r| r.open)
    }

    /// The topics the root reads besides the replies' own.
    pub(crate) fn root_topics(&self, session: &Entity<Session>, cx: &Context<Self>) -> Vec<Topic> {
        match &self.replies {
            Some(r) => RootModel::topics(session.read(cx).engine(), r.root.args()),
            None => Vec::new(),
        }
    }

    /// Rebuilds the root if what it reads moved or the minute turned; true if it changed.
    pub(crate) fn refresh_root(&mut self, cx: &Context<Self>) -> bool {
        let now = self.args.now;
        let engine = self.session.read(cx).engine();
        let Some(r) = self.replies.as_mut() else {
            return false;
        };
        let args = PanelArgs {
            now,
            ..r.root.args().clone()
        };
        r.root.refresh(engine, &args).redraw()
    }

    /// The channel `message` is in: the root's, or the replies'.
    pub(crate) fn channel_of(&self, message: MessageId) -> ChannelId {
        match &self.replies {
            Some(r) if r.open.root == Some(message) => r.open.channel,
            _ => self.channel,
        }
    }

    /// The thread under `root` (its summary pressed) opens.
    pub(crate) fn open_thread(&self, thread: ChannelId, root: MessageId, cx: &mut Context<Self>) {
        cx.emit(ChannelEvent::OpenThread(ThreadRef {
            thread,
            channel: self.channel,
            root: Some(root),
            workspace: self.args.workspace,
        }));
    }

    /// The root over the replies, as its channel's list draws it: a group named as the row is,
    /// at most the panel's width tall (then it scrolls), with the row's toolbar, menu and keys
    /// (`root`).
    pub(crate) fn root_element(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let acts = Acts::new(cx.weak_entity(), true, std::rc::Rc::clone(&self.tips));
        let replies = self.replies.as_mut()?;
        let row = replies.root.model().root.as_ref()?;
        let prepared = replies.prepared.get(row);
        replies.prepared.keep([row]);
        let (shown, ringed) = replies.place.shown(window, cx);
        // Drawn still: the root stands over the replies, not arriving (S6's motion is the
        // replies' rows').
        let (label, _) = rows::meta(&prepared, cx);
        let element = while_drawing(shown, || rows::draw(&prepared, &acts, None, window, cx));
        let plate = replies.place.plate(label, shown, ringed, element, cx);
        let theme = cx.theme();
        let l = &theme.layout;
        Some(
            div()
                .flex_none()
                .w_full()
                .border_b(theme.line.divider)
                .border_color(theme.colors.border_subtle)
                .child(
                    scroll_area("thread-root-scroll").max_height(l.panel).child(
                        self.keyed(div().w_full().flex().justify_center(), cx)
                            .child(plate),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The words for a thread with no replies.
    pub(crate) const fn no_replies() -> &'static str {
        words::NO_REPLIES
    }
}
