//! The Files panel (C24; the sample's `messaging.files`): in the right panel, headed "Files"
//! with its close button, the files sent in the open channel or DM, newest first, of one kind
//! or all. Each row is who sent it and when over the file's card, the one its message shows
//! ([`kizuna_session::attachments`]): Download, Preview (macOS) and how each stands.
//!
//! - **What opening it costs:** one request (a page of files' names), then the download links of
//!   the previews in view: small pictures the senders' apps made, read through the kit's shared
//!   picture cache and drawn at the card's tile. No original is read until Download or Preview.
//!   The next page comes as the end nears, and rows flung past ask for nothing. A link is
//!   asked for once: one that failed waits for Try again or the next connection.
//! - **Kept in step** by the messages pushed (the store's): a file posted shows, a message
//!   deleted takes its files away. Left ([`FilesPanel::leave`]), the list is forgotten, so a
//!   reconnect fetches nothing for it, and a preview on its way stops.
//!
//! **Keys.** Tab: Close, the kind, the list (one stop: ↑ ↓, Page Up and Down, Home, End; Enter
//! shows the file's message in the conversation), then the cards' own controls.

use std::collections::BTreeSet;
use std::ops::Range;

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, ScrollStrategy, Subscription,
    UniformListScrollHandle, uniform_list,
};
use kizuna_client_core::backend::media::FileKind;
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channels::files::KINDS;
use kizuna_client_view::channels::words::{
    CLOSE_FILES, FILES, FILES_FAILED, FILES_LOADING, FILES_LOADING_MORE, FILES_MORE_FAILED,
    FILES_SHOW,
};
use kizuna_client_view::channels::{FileRow, FilesArgs, FilesModel, FilesState};
use kizuna_session::{
    AttachmentId, ChannelId, Feed, Intent, MediaIntent, MessageId, Outcome, Session, SessionEvent,
    attachments, rendered,
};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{ROVING, name_with};
use kizuna_ui_kit::form::Debounce;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowKind, list_item};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::status::{
    Placement, SkeletonShape, empty_state, inline_error, screen_error, skeleton,
};
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::{
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
};

use crate::clock::Clock;
use crate::names::FILES_VIEW;

/// Ask for the next page this many rows before the end.
const LOAD_AHEAD: usize = 10;
/// A screenful for Page Up and Page Down.
const PAGE_ROWS: isize = 5;

/// What the panel asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesEvent {
    Close,
    /// Show the file's message in its place in the conversation.
    Jump(MessageId),
}

/// The Files panel for one channel or DM.
pub struct FilesPanel {
    session: Entity<Session>,
    feed: Feed<FilesModel>,
    close: FocusHandle,
    kind: FocusHandle,
    retry: FocusHandle,
    list: FocusHandle,
    /// The keyboard's row.
    current: usize,
    scroll: UniformListScrollHandle,
    /// The rows in view, and the model build they were.
    drawn: Option<(Range<usize>, u64)>,
    /// The rows this frame asked for last; `None` once [`FilesPanel::viewed`] has them.
    drawing: Option<Range<usize>>,
    /// The pause in scrolling before the links of the previews in view are asked for.
    links: Debounce,
    /// The previews whose link was asked for, however that went: not asked for again until
    /// Try again, another kind, or the next connection.
    linked: BTreeSet<AttachmentId>,
    _welcomed: Subscription,
    /// The model changed ([`FilesPanel::refill`]).
    _changed: Subscription,
}

impl EventEmitter<FilesEvent> for FilesPanel {}

fn feed(panel: &mut FilesPanel) -> &mut Feed<FilesModel> {
    &mut panel.feed
}

impl FilesPanel {
    /// `channel`'s files, its close button taking focus through `close` (the host's).
    pub fn new(
        session: Entity<Session>,
        channel: ChannelId,
        close: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = FilesArgs {
            channel,
            window: RowWindow::top(RowWindow::MAX_ROWS),
            calendar: clock.calendar().clone(),
            now_ms: clock.now_ms(),
        };
        // Named for tests ("list:Files"), like the kit's lists.
        let list = cx.focus_handle().tab_stop(true);
        name_with(&list, || format!("list:{FILES}"), cx);
        let welcomed = cx.subscribe(&session, |panel: &mut Self, _, event, cx| {
            if matches!(event, SessionEvent::Welcome(_)) {
                panel.linked.clear();
                panel.link(cx);
            }
        });
        let mut panel = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            close,
            kind: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            list,
            current: 0,
            scroll: UniformListScrollHandle::new(),
            drawn: None,
            drawing: None,
            links: Debounce::default(),
            linked: BTreeSet::new(),
            _welcomed: welcomed,
            _changed: cx.observe_self(Self::refill),
        };
        panel.fetch(FileKind::Any, cx);
        panel
    }

    /// The channel whose files it shows.
    #[must_use]
    pub fn channel(&self) -> ChannelId {
        self.feed.model().channel
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &FilesModel {
        self.feed.model()
    }

    /// Nothing shows the files any more: they are forgotten, and a preview on its way stops.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.links.cancel();
        let (channel, screen) = (self.channel(), cx.entity_id());
        self.tell(MediaIntent::ForgetChannelFiles { channel }, cx);
        self.session.update(cx, |s, cx| s.previews_left(screen, cx));
    }

    fn tell(&self, intent: MediaIntent, cx: &mut Context<Self>) -> Outcome {
        self.session
            .update(cx, |s, cx| s.handle(Intent::Media(intent), cx))
    }

    /// The first page of `kind`.
    fn fetch(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        let channel = self.channel();
        self.tell(MediaIntent::FetchChannelFiles { channel, kind }, cx);
    }

    /// Another kind chosen: its files from the top.
    fn show(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        if kind == self.feed.model().kind {
            return;
        }
        self.current = 0;
        self.linked.clear();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.fetch(kind, cx);
    }

    /// The next page, if there is one and none is on its way.
    fn more(&mut self, cx: &mut Context<Self>) -> Outcome {
        let channel = self.channel();
        self.tell(MediaIntent::FetchMoreChannelFiles { channel }, cx)
    }

    /// Every file loaded was deleted, and there are older ones: their page.
    fn refill(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        if model.more && model.rows.total == 0 {
            self.more(cx);
        }
    }

    /// Try again after a failure: the next page, else the first.
    fn again(&mut self, cx: &mut Context<Self>) {
        self.linked.clear();
        self.link(cx);
        if self.feed.model().more_failed.is_none() || self.more(cx) == Outcome::Unchanged {
            self.fetch(self.feed.model().kind, cx);
        }
    }

    /// The list asked for `range`: once the frame is done, [`FilesPanel::viewed`] (it can't while
    /// the list draws from the model), if they changed. Each frame the list asks for a row to
    /// measure before the ones in view, so only the last asked for count.
    fn drew(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if self.drawing.replace(range).is_some() {
            return;
        }
        let me = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = me.update(cx, |panel, cx| {
                let Some(range) = panel.drawing.take() else {
                    return;
                };
                let now = (range.clone(), panel.feed.memo().builds());
                if panel.drawn.as_ref() == Some(&now) {
                    return;
                }
                let moved = panel.drawn.as_ref().is_some_and(|(r, _)| *r != range);
                panel.drawn = Some(now);
                panel.viewed(range, moved, cx);
            });
        });
    }

    /// The rows in view: the model's window follows them, the next page comes as the end nears,
    /// and the previews in view get their links (at once as files arrive, after a pause while
    /// `moved` by scrolling).
    fn viewed(&mut self, range: Range<usize>, moved: bool, cx: &mut Context<Self>) {
        let rows = &self.feed.model().rows;
        let inside = range.start >= rows.start && range.end <= rows.start + rows.as_slice().len();
        if !inside {
            let mut args = self.feed.memo().args().clone();
            let start = range.start.saturating_sub(RowWindow::MAX_ROWS / 4);
            args.window = RowWindow::new(start, RowWindow::MAX_ROWS);
            self.feed.set_args(args, feed, cx);
        }
        if moved {
            self.links.restart(cx, Self::link);
        } else {
            self.link(cx);
        }
        let model = self.feed.model();
        if model.more && range.end + LOAD_AHEAD >= model.rows.total {
            self.more(cx);
        }
    }

    /// Asks for the links the previews in view wait for.
    fn link(&mut self, cx: &mut Context<Self>) {
        let Some((range, _)) = self.drawn.clone() else {
            return;
        };
        let mut files = self.feed.model().to_link(range);
        files.retain(|file| self.linked.insert(*file));
        if !files.is_empty() {
            self.tell(MediaIntent::ShowFiles { files }, cx);
        }
    }

    /// The keyboard goes `by` rows on.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.feed.model().rows.total.saturating_sub(1);
        self.current = self.current.saturating_add_signed(by).min(last);
        self.scroll
            .scroll_to_item(self.current, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Enter on the list: the keyboard's file's message.
    fn entered(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "enter" || !self.list.is_focused(window) {
            return;
        }
        if let Some(row) = self.feed.model().rows.get(self.current) {
            cx.emit(FilesEvent::Jump(row.message));
            cx.stop_propagation();
        }
    }
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(FILES_VIEW, cx);
        let m = self.feed.model().clone();
        // Files went (a message deleted): the keyboard stays inside.
        self.current = self.current.min(m.rows.total.saturating_sub(1));
        let close = icon_button("files-close", Icon::X, CLOSE_FILES)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FilesEvent::Close)));
        let header = pane_header("files-title", m.heading.clone(), 2)
            .kind(TitleKind::Pane)
            .child(close);
        let me = cx.weak_entity();
        let kind = select(
            "files-kind",
            FILES_SHOW,
            KINDS.iter().map(|(_, label)| option(*label)),
        )
        .value(KINDS.iter().position(|(kind, _)| *kind == m.kind))
        .focusable(&self.kind)
        .on_change(move |i, _, cx| {
            if let Some((kind, _)) = KINDS.get(i) {
                let _ = me.update(cx, |panel, cx| panel.show(*kind, cx));
            }
        });
        let s = cx.theme().space;
        let again = cx.listener(|p: &mut Self, _: &ClickEvent, _, cx| p.again(cx));
        let body: AnyElement = match &m.state {
            FilesState::Loading => {
                skeleton("files-loading", FILES_LOADING, SkeletonShape::Rows(6)).into_any_element()
            }
            FilesState::Failed(why) => screen_error("files-failed", FILES_FAILED, why.clone())
                .focusable(&self.retry)
                .on_retry(again)
                .into_any_element(),
            FilesState::Empty(title, how) => empty_state("files-empty", Icon::File, *title)
                .level(3)
                .sentence(*how)
                .placement(Placement::Panel)
                .into_any_element(),
            FilesState::Ready => self.list(&m, window, cx),
        };
        let foot: Option<AnyElement> = if let Some(why) = &m.more_failed {
            let again = cx.listener(|p: &mut Self, _: &ClickEvent, _, cx| p.again(cx));
            Some(
                inline_error("files-more-failed", format!("{FILES_MORE_FAILED} {why}"))
                    .focusable(&self.retry)
                    .on_retry(again)
                    .into_any_element(),
            )
        } else {
            m.loading_more.then(|| {
                muted(FILES_LOADING_MORE)
                    .readable("files-loading-more")
                    .into_any_element()
            })
        };
        div()
            .id("files")
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().px(s.s3).pt(s.s3).pb(s.s2).child(kind))
            .child(div().flex_1().min_h_0().child(body))
            .children(foot.map(|foot| div().px(s.s3).py(s.s2).child(foot)))
    }
}

impl FilesPanel {
    /// The files: one Tab stop whose current row screen readers follow.
    fn list(&self, m: &FilesModel, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let focused = self.list.is_focused(window);
        let rows = uniform_list(
            "file-rows",
            m.rows.total,
            cx.processor(move |panel: &mut Self, range: Range<usize>, _, cx| {
                panel.drew(range.clone(), cx);
                let m = panel.feed.model();
                // How many there are, once all are here.
                let all = !(m.more || m.loading_more || m.more_failed.is_some());
                let of = all.then_some(m.rows.total);
                range
                    .map(|i| {
                        let row = panel.feed.model().rows.get(i).cloned();
                        row_element((i, of), row.as_ref(), focused && i == panel.current, cx)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        // Every row is as tall as the one measured: one the model has.
        .with_width_from_item(Some(m.rows.start))
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .id("files-list")
            .key_context(ROVING)
            .track_focus(&self.list)
            .role(Role::List)
            .aria_label(SharedString::new_static(FILES))
            .size_full()
            .on_action(cx.listener(|p, _: &SelectNext, _, cx| p.step(1, cx)))
            .on_action(cx.listener(|p, _: &SelectPrev, _, cx| p.step(-1, cx)))
            .on_action(cx.listener(|p, _: &SelectFirst, _, cx| p.step(isize::MIN, cx)))
            .on_action(cx.listener(|p, _: &SelectLast, _, cx| p.step(isize::MAX, cx)))
            .on_action(cx.listener(|p, _: &SelectPageDown, _, cx| p.step(PAGE_ROWS, cx)))
            .on_action(cx.listener(|p, _: &SelectPageUp, _, cx| p.step(-PAGE_ROWS, cx)))
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, window, cx| {
                p.entered(event, window, cx);
            }))
            .child(rows)
            .into_any_element()
    }
}

/// Row `i` (`of` how many, once known): who sent the file and when (pressing it shows the
/// message), over the file's card. Every row has the same height. Outside the model's window for a moment: blank.
fn row_element(
    (i, of): (usize, Option<usize>),
    row: Option<&FileRow>,
    current: bool,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let s = cx.theme().space;
    let line = div().id(("file-row", i)).w_full().px(s.s2).pb(s.s3);
    let Some(row) = row else {
        return line.into_any_element();
    };
    let message = row.message;
    let author = Person::new(&row.author_id.to_string(), row.author.clone());
    let face = avatar(("file-face", i), &author)
        .avatar_size(AvatarSize::S20)
        .in_row()
        .decorative();
    let who = list_item(("file-from", i), row.author.clone())
        .kind(RowKind::Line)
        .leading(face)
        .time(row.time.clone())
        .accessible_name(row.a11y_label.clone())
        .current(current)
        .on_click(cx.listener(move |p, _, _, cx| {
            p.current = i;
            cx.emit(FilesEvent::Jump(message));
        }));
    let card = attachments::file(("file", i).into(), &row.file, cx.entity_id(), cx);
    line.role(Role::ListItem)
        .aria_position_in_set(i + 1)
        .when_some(of, |line, of| line.aria_size_of_set(of))
        .child(who)
        .child(div().px(s.s1).child(card))
        .into_any_element()
}
