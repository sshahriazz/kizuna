//! Every direct message (docs/04 §9.11 "DM list"; ⌘⇧K, the rail's DM tile): a search field and
//! New message over the DMs and groups as line rows, newest first. A search shows the DMs it
//! found instead (a person's or a group's name), in the server's order.
//!
//! The rows are a list box with roving focus (one Tab stop, ↑ ↓, Home and End, type-ahead);
//! ↓ in the search field goes on to it. Pressing a row (Enter or Space on it) opens the DM.
//! Nearing the end, by keys or the wheel, loads the next page. While the first page loads,
//! the skeleton; if it failed, the screen error with Try again; with none, the empty state
//! and New message. A later fetch that failed says so over the rows, with Try again.
//!
//! It redraws when its model changes (the DMs, names, presence, read state, which is open),
//! never for the connection alone.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, ScrollEvent, ScrollHandle, SharedString,
    Styled as _, Subscription, Window, div,
};
use kizuna_client_core::backend::conversation::limits::DMS_PAGE_MAX;
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channel::Minute;
use kizuna_client_view::dms::{
    DmListArgs, DmListModel, DmListState, EMPTY, LOAD_FAILED, LOADING, NEW_MESSAGE, SEARCH,
    SEARCHING,
};
use kizuna_session::{
    CommandId, ConversationReply, Feed, Intent, Outcome, Reply, Session, SessionEvent, rendered,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::motion::WallWake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text_editor::MoveDown;

use crate::names::{LIST_VIEW, NEW_MESSAGE as NEW_MESSAGE_KEY};
use crate::rows::line_row;
use crate::{DmsEvent, NewMessage, want_dms};

/// How many rows the skeleton stands for.
const SKELETON_ROWS: usize = 8;
/// Within this many rows of the last, the next page loads.
const LOAD_AHEAD: usize = 10;

/// Now, as Unix ms: the app's clock, so tests can set it.
pub type WallClock = std::rc::Rc<dyn Fn(&gpui::App) -> i64>;

/// The DM list. Make it with `cx.new` and [`DmListScreen::new`].
pub struct DmListScreen {
    session: Entity<Session>,
    args: DmListArgs,
    feed: Feed<DmListModel>,
    /// The app's clock: the muted rows are read at its minute.
    wall: WallClock,
    /// Wakes when a timed mute stops counting (the model says when).
    mute_wake: WallWake,
    field: Entity<TextField>,
    rows: RovingList,
    /// The model build the rows were last labelled from.
    labelled: Option<u64>,
    new_message: FocusHandle,
    scroll: ScrollHandle,
    /// The search on its way: its id.
    asked: Option<CommandId>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DmsEvent> for DmListScreen {}

fn feed(screen: &mut DmListScreen) -> &mut Feed<DmListModel> {
    &mut screen.feed
}

fn rows_of(screen: &mut DmListScreen) -> &mut RovingList {
    &mut screen.rows
}

impl DmListScreen {
    /// The DM list, its muted rows read by `wall`'s minute.
    pub fn new(session: Entity<Session>, wall: WallClock, cx: &mut Context<Self>) -> Self {
        want_dms(&session, cx);
        let args = DmListArgs {
            window: RowWindow::top(RowWindow::MAX_ROWS),
            found: None,
            now: Minute::of_unix_ms(wall(cx)),
        };
        let model = Feed::new(&session, args.clone(), feed, cx);
        let field = cx.new(|cx| TextField::filter(SEARCH, cx));
        let editor = field.read(cx).editor().clone();
        let subscriptions = vec![
            cx.subscribe(
                &editor,
                |screen: &mut Self, _, event: &TextEditorEvent, cx| {
                    if *event == TextEditorEvent::Changed {
                        screen.search(cx);
                    }
                },
            ),
            cx.subscribe(
                &session,
                |screen: &mut Self, _, event: &SessionEvent, cx| {
                    screen.replied(event, cx);
                },
            ),
        ];
        Self {
            session,
            args,
            feed: model,
            wall,
            mute_wake: WallWake::new(),
            field,
            rows: RovingList::new(Vec::new(), false, cx),
            labelled: None,
            new_message: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            asked: None,
            _subscriptions: subscriptions,
        }
    }

    /// A timed mute stopped counting: the rows are built for this minute, so the row loses
    /// its muted look on time (docs/04 §9.5 "DM rows").
    fn minute_moved(&mut self, cx: &mut Context<Self>) {
        self.mute_wake.woke();
        self.args.now = Minute::of_unix_ms((self.wall)(cx));
        self.feed.set_args(self.args.clone(), feed, cx);
        cx.notify();
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &DmListModel {
        self.feed.model()
    }

    /// The search field (tests).
    #[must_use]
    pub const fn field(&self) -> &Entity<TextField> {
        &self.field
    }

    /// Hands the engine `intent`.
    fn intent(&self, intent: ConversationIntent, cx: &mut Context<Self>) -> Outcome {
        self.session
            .update(cx, |s, cx| s.handle(Intent::Conversation(intent), cx))
    }

    /// Shows `found` (a search's), or the list (`None`).
    fn show(
        &mut self,
        found: Option<Vec<kizuna_client_core::backend::Dm>>,
        cx: &mut Context<Self>,
    ) {
        if self.args.found != found {
            self.args.found = found;
            self.feed.set_args(self.args.clone(), feed, cx);
        }
    }

    /// The field changed: search for what it says (empty: the list again).
    fn search(&mut self, cx: &mut Context<Self>) {
        let text = self.field.read(cx).editor().read(cx).editor().plain_text();
        let query = text.trim().to_owned();
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(None, cx));
        if query.is_empty() {
            self.asked = None;
            self.waited(cx);
            self.show(None, cx);
            return;
        }
        let search = ConversationIntent::SearchDms {
            query,
            limit: DMS_PAGE_MAX,
        };
        match self.intent(search, cx) {
            Outcome::Sent(id) => {
                self.asked = Some(id);
                searching(&self.field, &self.session, cx);
            }
            Outcome::Refused(refusal) => {
                // An earlier search's reply no longer answers this field.
                self.asked = None;
                self.waited(cx);
                let why = SharedString::from(refusal.message().to_owned());
                editor.update(cx, |e, cx| e.set_error(Some(why), cx));
            }
            _ => {
                self.asked = None;
                self.waited(cx);
            }
        }
    }

    /// No search waits any more: the field's icon stops.
    fn waited(&self, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| f.search_answered(cx));
    }

    /// The server answered the search on its way.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.asked != Some(*id) {
            return;
        }
        self.asked = None;
        self.waited(cx);
        match result {
            Ok(Reply::Conversation(ConversationReply::Dms(page))) => {
                self.show(Some(page.dms.clone()), cx);
            }
            Ok(_) => {}
            Err(error) => {
                let why = SharedString::from(error.message().to_owned());
                let editor = self.field.read(cx).editor().clone();
                editor.update(cx, |e, cx| e.set_error(Some(why), cx));
            }
        }
    }

    /// Try again: the list's first page.
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.intent(ConversationIntent::FetchDms, cx);
    }

    /// The keyboard's place moved to row `index`: near the end, the next page.
    fn moved(screen: &mut Self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        let model = screen.feed.model();
        if model.more && index.saturating_add(LOAD_AHEAD) >= model.rows.total {
            screen.intent(ConversationIntent::FetchMoreDms, cx);
        }
    }

    /// The wheel moved the rows: near the end, the next page.
    fn scrolled(&mut self, cx: &mut Context<Self>) {
        if !self.feed.model().more {
            return;
        }
        let ahead = cx.theme().size.row_line * LOAD_AHEAD as f32;
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left <= ahead {
            self.intent(ConversationIntent::FetchMoreDms, cx);
        }
    }

    /// The rows' names for the roving list, when the model changed.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        let builds = self.feed.memo().builds();
        if self.labelled == Some(builds) {
            return;
        }
        self.labelled = Some(builds);
        let labels = self
            .feed
            .model()
            .rows
            .iter()
            .map(|(_, row)| SharedString::from(row.label.clone()))
            .collect();
        self.rows.set_labels(labels, cx);
    }

    /// The rows, as a list box.
    fn list(&self, model: &DmListModel, cx: &mut Context<Self>) -> AnyElement {
        let s = cx.theme().space;
        let mut list = div()
            .id("dm-list")
            .role(Role::ListBox)
            .aria_label(SharedString::from(model.a11y_label.clone()))
            .aria_description(SharedString::from(model.a11y_summary.clone()))
            .flex()
            .flex_col()
            .px(s.s2)
            .py(s.s2);
        for (i, row) in model.rows.iter().take(self.rows.len()) {
            let channel = row.channel;
            list = list.child(line_row(row, &self.rows.handle(i)).on_click(
                cx.listener(move |_: &mut Self, _, _, cx| cx.emit(DmsEvent::Open(channel))),
            ));
        }
        let list = focus::roving(list, Axis::Vertical, rows_of, Self::moved, cx);
        div()
            .flex_1()
            .min_h_0()
            .on_scroll(cx.listener(|screen: &mut Self, _: &ScrollEvent, _, cx| {
                screen.scrolled(cx);
            }))
            .child(
                scroll_area("dm-list-scroll")
                    .track(&self.scroll)
                    .child(list),
            )
            .into_any_element()
    }

    /// What shows under the bar: the skeleton, the error, the empty state, or the rows.
    fn body(&self, model: &DmListModel, cx: &mut Context<Self>) -> AnyElement {
        let retry = cx.listener(|screen: &mut Self, _: &ClickEvent, _, cx| screen.retry(cx));
        match model.state {
            DmListState::NotAsked | DmListState::Loading => skeleton(
                "dm-list-loading",
                LOADING,
                SkeletonShape::Rows(SKELETON_ROWS),
            )
            .into_any_element(),
            DmListState::Failed => {
                let note = model.note.clone();
                let text = note
                    .as_ref()
                    .map_or(LOAD_FAILED, |n| n.text.as_str())
                    .to_owned();
                let detail = note.and_then(|n| n.detail).unwrap_or_default();
                screen_error("dm-list-failed", text, detail)
                    .on_retry(retry)
                    .into_any_element()
            }
            DmListState::Ready if model.rows.total == 0 => {
                let text = model
                    .note
                    .as_ref()
                    .map_or(EMPTY, |n| n.text.as_str())
                    .to_owned();
                if model.searching {
                    empty_state("dm-list-empty", Icon::Search, text).into_any_element()
                } else {
                    empty_state("dm-list-empty", Icon::Dm, text)
                        .action(new_message_button(&self.new_message, ButtonStyle::Primary))
                        .into_any_element()
                }
            }
            DmListState::Ready => {
                // A later fetch failed: the rows are the ones from before.
                let failed = model.note.as_ref().filter(|n| n.retry).map(|n| {
                    inline_error("dm-list-refresh-failed", n.text.clone()).on_retry(retry)
                });
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .children(failed)
                    .child(self.list(model, cx))
                    .into_any_element()
            }
        }
    }
}

/// New message, which opens the picker (⌘N).
fn new_message_button(focus: &FocusHandle, style: ButtonStyle) -> Button {
    button("dm-new-message", NEW_MESSAGE)
        .variant(style)
        .icon(Icon::Plus)
        .shortcut(NEW_MESSAGE_KEY)
        .focusable(focus)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(NewMessage), cx))
}

impl Render for DmListScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(LIST_VIEW, cx);
        let (ends, now_ms) = (self.feed.model().mute_ends_ms, (self.wall)(cx));
        self.mute_wake.follow(ends, now_ms, Self::minute_moved, cx);
        self.rows.sync(window);
        self.relabel(cx);
        let model = self.feed.model().clone();
        let s = cx.theme().space;
        let empty = model.state == DmListState::Ready && model.rows.total == 0;
        // The empty state has its own New message; the bar's would be a second.
        let bar_button = (!empty || model.searching)
            .then(|| new_message_button(&self.new_message, ButtonStyle::Secondary));
        let first_row = (!self.rows.is_empty()).then(|| self.rows.handle(0));
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(s.s3)
            .px(s.s4)
            .py(s.s3)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_action(move |_: &MoveDown, window, cx| {
                        // ↓ in the field goes on to the rows.
                        if let Some(first) = &first_row {
                            window.focus(first, cx);
                        }
                    })
                    .child(self.field.clone()),
            )
            .children(bar_button);
        div()
            .id("dm-list-screen")
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.body(&model, cx)),
            )
    }
}

/// A search went to the server: after `delay-pending` the field sways and "Searching…" is
/// said (docs/04 §9.3 *Search field*).
pub(crate) fn searching<V>(
    field: &Entity<TextField>,
    session: &Entity<Session>,
    cx: &mut Context<V>,
) {
    let session = session.downgrade();
    field.update(cx, |f, cx| {
        f.search_sent(
            move |cx| {
                session
                    .update(cx, |s, cx| s.announce(SEARCHING, false, cx))
                    .ok();
            },
            cx,
        );
    });
}
