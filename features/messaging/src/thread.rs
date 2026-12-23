//! Threads in the channel screen (docs/04 §9.6 "Thread summary", 9.3):
//!
//! - A thread summary pressed asks the host to open its thread
//!   ([`crate::ChannelEvent::OpenThread`]).
//! - [`ChannelScreen::replies`]: the screen on a thread's own channel, for the thread panel. Its
//!   root message (its channel's row, read where it was written; reacting to it reacts there),
//!   with the row's toolbar, menu and keys as any message in a list (`root`), scrolls with the
//!   replies as v1's thread did: once their start is loaded it is the list's first row, the
//!   divider "12 replies" (v1's) under it ([`ChannelScreen::thread_head`]; one list item, the
//!   list's own keyboard place, so Home, Page Up and ↑ reach it, and focus stays in the list
//!   however far it scrolls). While no reply is listed (loading, failed, none yet) it stands at
//!   the top on its own, over "No replies yet". A root
//!   nothing loaded has (the thread opened from a notification in a channel not open) is
//!   fetched on its own (G13; the store asks once at a time and keeps one the server says is
//!   gone as gone); while that failed, a Try again stands in its place, and it is asked anew
//!   once the connection is back. The list is named "Replies". It never tells the engine it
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
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::virtual_list::{Row, while_drawing};

use crate::clock::Clock;
use crate::rows::{self, Acts, RowCache};
use crate::screen::{ChannelEvent, ChannelScreen};

/// The selector tests find the replies' divider by.
pub const HEAD: &str = "replies-divider";
/// The selector tests find the root's Try again by (its fetch failed).
pub const ROOT_FAILED: &str = "thread-root-failed";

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

    /// Asks for the root on its own if nothing loaded has it and it may be asked for (the
    /// store asks once at a time; not while it failed, nor once it is gone).
    pub(crate) fn fetch_root(&mut self, cx: &mut Context<Self>) {
        let Some((channel, message)) = self.replies.as_ref().and_then(|r| r.root.model().fetch)
        else {
            return;
        };
        self.intent(Intent::FetchMessage { channel, message }, cx);
    }

    /// The root's fetch failed: "Couldn't load…" with Try again (asks for it anew), in its place.
    fn root_failed(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (channel, message) = self.replies.as_ref()?.root.model().failed?;
        let theme = cx.theme();
        let screen = cx.weak_entity();
        let notice =
            inline_error("root-failed-notice", words::ROOT_FAILED).on_retry(move |_, _, cx| {
                screen
                    .update(cx, |screen, cx| {
                        screen.intent(Intent::FetchMessage { channel, message }, cx);
                    })
                    .ok();
            });
        Some(
            div()
                .id(ROOT_FAILED)
                .debug_selector(|| ROOT_FAILED.into())
                .w_full()
                .py(theme.space.day)
                .px(theme.space.message_x)
                .child(notice)
                .into_any_element(),
        )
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

    /// The root on its own (no reply listed): its plate, as its channel's list draws the row (a
    /// group named as the row is), with the row's toolbar, menu and keys (`root`); `None` until
    /// it is known.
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
        let Some(plate) = self.root_plate(window, cx) else {
            return self.root_failed(cx);
        };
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

    /// The replies' first row at their start, as v1's thread drew it: the root, as its
    /// channel's list draws the row (its toolbar, menu and keys: the list's own place, `root`),
    /// then under it the divider "12 replies" ("Replies" while the count isn't known). One list
    /// item, heard as the root and its count; while the root's fetch failed, its Try again
    /// stands in the root's place; while the root isn't known (or is gone), the divider alone.
    pub(crate) fn thread_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let text = self
            .replies
            .as_ref()
            .and_then(|r| r.root.model().replies.clone())
            .map_or_else(
                || SharedString::new_static(words::REPLIES),
                SharedString::from,
            );
        let divider = rows::divider_row(&text, false, cx);
        let divider = div().id(HEAD).debug_selector(|| HEAD.into()).child(divider);
        if let Some((label, root)) = self.head_root(window, cx) {
            return Row::new(format!("{label}, {text}"), root).trail(divider);
        }
        if let Some(failed) = self.root_failed(cx) {
            return Row::new(format!("{}, {text}", words::ROOT_FAILED), failed).trail(divider);
        }
        Row::new(text, divider)
    }

    /// The root drawn as the replies' head (in the list's row, as it stands: hovered, the
    /// keyboard's place), and its label; `None` until it is known.
    fn head_root(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(SharedString, AnyElement)> {
        let acts = Acts::new(cx.weak_entity(), true, std::rc::Rc::clone(&self.tips));
        let replies = self.replies.as_mut()?;
        let row = replies.root.model().root.as_ref()?;
        let prepared = replies.prepared.get(row);
        replies.prepared.keep([row]);
        let (label, _) = rows::meta(&prepared, cx);
        // Drawn still: the root leads the replies, not arriving (S6's motion is the replies'
        // rows').
        let element = rows::draw(&prepared, &acts, None, window, cx);
        let space = cx.theme().space.s3;
        let root = div()
            .id(crate::root::THREAD_ROOT)
            .debug_selector(|| crate::root::THREAD_ROOT.into())
            .py(space)
            .child(element)
            .into_any_element();
        Some((label, root))
    }

    /// The words for a thread with no replies.
    pub(crate) const fn no_replies() -> &'static str {
        words::NO_REPLIES
    }
}
