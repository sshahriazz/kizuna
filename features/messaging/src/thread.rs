//! Threads in the channel screen (docs/04 §9.6 "Thread summary", 9.3):
//!
//! - A thread summary pressed asks the host to open its thread
//!   ([`crate::ChannelEvent::OpenThread`]).
//! - [`ChannelScreen::replies`]: the screen on a thread's own channel, for the thread panel. Its
//!   root message (its channel's row, read where it was written; reacting to it reacts there),
//!   with the row's toolbar, menu and keys as any message in a list (`root`), scrolls with the
//!   replies as v1's thread did: it leads the replies' first row once their start is loaded
//!   ([`ChannelScreen::thread_head`]), that row the divider "12 replies" (v1's). While no reply
//!   is listed (loading, failed, none yet) it stands at the top, over "No replies yet". A root
//!   nothing loaded has (the thread opened from a notification in a channel not open) is
//!   fetched on its own, once (G13). The list is named "Replies". It never tells the engine it
//!   is viewed (the main pane's channel keeps its "New messages" divider); it marks the replies
//!   read as they show at the newest, as any channel.

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Window, div,
};
use kizuna_client_view::threads::{PanelArgs, RootModel, ThreadRef, words};
use kizuna_client_view::{Memo, ViewModel as _};
use kizuna_session::{ChannelId, Intent, MessageId, Session, Topic};
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::virtual_list::{Row, while_drawing};

use crate::clock::Clock;
use crate::rows::{self, Acts, RowCache};
use crate::screen::{ChannelEvent, ChannelScreen};

/// The selector tests find the replies' divider by.
pub const HEAD: &str = "replies-divider";

/// A replies screen's thread and its root.
pub(crate) struct Replies {
    pub open: ThreadRef,
    pub root: Memo<RootModel>,
    /// The root's row, put together once (as the list's rows are).
    pub prepared: RowCache,
    /// The root's own place: its focus, hover and where it drew (`root`).
    pub place: crate::root::RootPlace,
    /// The root was asked for on its own (nothing loaded had it): asked once.
    pub fetched: bool,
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
                fetched: false,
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
    pub(crate) fn refresh_root(&mut self, cx: &mut Context<Self>) -> bool {
        let now = self.args.now;
        let engine = self.session.read(cx).engine();
        let Some(r) = self.replies.as_mut() else {
            return false;
        };
        let args = PanelArgs {
            now,
            ..r.root.args().clone()
        };
        let changed = r.root.refresh(engine, &args).redraw();
        self.fetch_root(cx);
        changed
    }

    /// Asks for the root on its own if nothing loaded has it (once).
    pub(crate) fn fetch_root(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.replies.as_mut() else {
            return;
        };
        let Some((channel, message)) = r.root.model().fetch.filter(|_| !r.fetched) else {
            return;
        };
        r.fetched = true;
        self.intent(Intent::FetchMessage { channel, message }, cx);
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

    /// The root's plate, as its channel's list draws the row (a group named as the row is), with
    /// the row's toolbar, menu and keys (`root`); `None` until it is known.
    fn root_plate(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let acts = Acts::new(cx.weak_entity(), true, std::rc::Rc::clone(&self.tips));
        let replies = self.replies.as_mut()?;
        let row = replies.root.model().root.as_ref()?;
        let prepared = replies.prepared.get(row);
        replies.prepared.keep([row]);
        let (shown, ringed) = replies.place.shown(window, cx);
        // Drawn still: the root leads the replies, not arriving (S6's motion is the replies'
        // rows').
        let (label, _) = rows::meta(&prepared, cx);
        let element = while_drawing(shown, || rows::draw(&prepared, &acts, None, window, cx));
        Some(replies.place.plate(label, shown, ringed, element, cx))
    }

    /// The root while no reply is listed (loading, failed, none yet): at the top, at most the
    /// panel's width tall (then it scrolls), with the message keys on it.
    pub(crate) fn root_element(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let plate = self.root_plate(window, cx)?;
        let theme = cx.theme();
        let (panel, space) = (theme.layout.panel, theme.space.s2);
        Some(
            div()
                .flex_none()
                .w_full()
                .child(
                    scroll_area("thread-root-scroll")
                        .max_height(panel)
                        .child(self.keyed(div().w_full().pt(space), cx).child(plate)),
                )
                .into_any_element(),
        )
    }

    /// The replies' first row at their start, as v1's thread drew it: the root leading it
    /// (outside the row, scrolling with the replies; the list's keys are around it), then the
    /// divider "12 replies" ("Replies" while the count isn't known).
    pub(crate) fn thread_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let lead = self.root_plate(window, cx);
        let text = self
            .replies
            .as_ref()
            .and_then(|r| r.root.model().replies.clone())
            .map_or_else(
                || SharedString::new_static(words::REPLIES),
                SharedString::from,
            );
        let divider = rows::divider_row(&text, false, cx);
        let row = Row::new(
            text,
            div().id(HEAD).debug_selector(|| HEAD.into()).child(divider),
        );
        match lead {
            Some(lead) => row.lead(lead),
            None => row,
        }
    }

    /// The words for a thread with no replies.
    pub(crate) const fn no_replies() -> &'static str {
        words::NO_REPLIES
    }
}
