//! The member list in the right panel (docs/04 §9.5 "Right panel" and "Pane header", §9.4 "List
//! item"; the sample's member list): "Members, 14" as the pane's heading with Close, "Find a
//! member", then the members grouped by role in a fixed-height list that loads a page at a time
//! as it nears its end. Presence moves people within their group as it changes; the rows in
//! view are watched.
//!
//! **Keys.** Tab: Close, the field, the list (one stop); the rest is `members_keys`'s. A search
//! waiting on the server sways the field's icon and says "Searching…" (docs/04 §9.3).
//!
//! **Search as you type** (docs/04 §7.2.1 `delay-search`, G60): typing waits for a pause before
//! it asks, so a name typed is one request, and Enter asks at once. The members shown stay
//! until the new ones come, and only the latest search's answer shows: an older one's, however
//! late, is dropped.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, ScrollStrategy,
    SharedString, Styled as _, Subscription, Task, UniformListScrollHandle, Window, div, size,
    uniform_list,
};
use kizuna_client_core::backend::{PersonId, WorkspaceId};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent};
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::kept::Kept;
use kizuna_client_view::people::{
    ListState, MemberListArgs, MemberListModel, MemberPages, MemberRow, words as w,
};
use kizuna_session::{Feed, Intent, Outcome, Session, SessionEvent, rendered};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{ROVING, name_with};
use kizuna_ui_kit::form::{Debounce, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::TriggerBounds;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text_editor::TextEditorEvent;
use kizuna_ui_kit::{
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
};

use crate::MEMBER_LIST;
use crate::clock::Clock;
use crate::host::PeopleHost;
use crate::member_rows::{self, OnMember};
use crate::members_keys::{PAGE_ROWS, Step};
use crate::names::MEMBERS_VIEW;

/// The watcher name of the members in view.
const WATCH: &str = "member-list";
/// Ask for the next page this many rows before the end.
const LOAD_AHEAD: usize = 20;

/// What the member list asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembersEvent {
    /// Close the panel.
    Close,
}

/// The member list. Make it with `cx.new` and [`MembersPanel::new`].
pub struct MembersPanel {
    session: Entity<Session>,
    host: Entity<PeopleHost>,
    /// The pages for what was last searched, and those shown before while they are on their way.
    pages: Kept<MemberPages>,
    /// The pause before a search goes.
    pause: Debounce,
    pub(crate) feed: Feed<MemberListModel>,
    field: Entity<TextField>,
    pub(crate) list: FocusHandle,
    close: FocusHandle,
    retry: FocusHandle,
    /// The keyboard's member (their row follows them as the list reorders).
    pub(crate) current: Option<PersonId>,
    /// Where the keyboard's row was drawn (the profile popover anchors there).
    pub(crate) current_at: TriggerBounds,
    pub(crate) scroll: UniformListScrollHandle,
    /// Whom the list last watched.
    watched: Vec<PersonId>,
    /// The rows in view, as the list last drew them.
    drawn: Option<Range<usize>>,
    /// The rows this frame asked for last; `None` once [`MembersPanel::viewed`] has them.
    drawing: Option<Range<usize>>,
    /// The minute moving on: statuses run out, do not disturb ends, people move.
    _minutes: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<MembersEvent> for MembersPanel {}

fn feed(panel: &mut MembersPanel) -> &mut Feed<MemberListModel> {
    &mut panel.feed
}

impl MembersPanel {
    /// `workspace`'s members; `close` is its Close button's focus (the shell's, where focus
    /// lands as the right panel opens).
    pub fn new(
        session: Entity<Session>,
        host: Entity<PeopleHost>,
        workspace: WorkspaceId,
        close: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let pages = MemberPages::new(workspace, "");
        let args = MemberListArgs {
            pages: Arc::new(pages.clone()),
            window: RowWindow::top(RowWindow::MAX_ROWS),
            now_ms: Clock::current(cx).minute_ms(),
        };
        let field = cx.new(|cx| TextField::filter(w::FIND_A_MEMBER, cx));
        let editor = field.read(cx).editor().clone();
        let typed = cx.subscribe(
            &editor,
            |panel: &mut Self, _, event: &TextEditorEvent, cx| match event {
                TextEditorEvent::Changed => panel.pause.restart(cx, Self::find),
                TextEditorEvent::Submit => panel.find(cx),
            },
        );
        let replies = cx.subscribe(&session, |panel: &mut Self, _, event, cx| {
            let fresh = !panel.pages.now.loaded();
            if let SessionEvent::Reply(id, result) = event
                && panel.pages.now.replied(*id, result)
            {
                panel.pages.answered();
                panel.field.update(cx, |f, cx| f.search_answered(cx));
                if fresh {
                    // Another search's members: from the top, the keyboard on nobody yet.
                    panel.current = None;
                    panel.drawn = None;
                    panel.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
                panel.changed(cx);
                // The rows in view now: watched, the window moved if it must, and the next page
                // asked for if they are near the end.
                if let Some(range) = panel.drawn.clone() {
                    panel.viewed(range, cx);
                }
            }
        });
        // Named for tests ("list:Members"), like the kit's lists.
        let list = cx.focus_handle().tab_stop(true);
        name_with(&list, || format!("list:{}", w::MEMBERS), cx);
        let mut panel = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            host,
            pages: Kept::new(pages),
            pause: Debounce::default(),
            field,
            list,
            close,
            retry: cx.focus_handle().tab_stop(true),
            current: None,
            current_at: TriggerBounds::new(),
            scroll: UniformListScrollHandle::new(),
            watched: Vec::new(),
            drawn: None,
            drawing: None,
            _minutes: minutes(cx),
            _subscriptions: [typed, replies],
        };
        panel.more(cx);
        panel
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &MemberListModel {
        self.feed.model()
    }

    /// The workspace listed.
    #[must_use]
    pub fn workspace(&self) -> WorkspaceId {
        self.pages.now.workspace
    }

    /// Where Tab lands first: Close.
    #[must_use]
    pub fn first_focus(&self) -> &FocusHandle {
        &self.close
    }

    /// Stops watching the members in view (the panel closed or lists another workspace).
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.watched.clear();
        self.intent(
            Intent::Identity(IdentityIntent::WatchPresenceFor {
                watcher: WATCH,
                people: Vec::new(),
            }),
            cx,
        );
    }

    fn intent(&self, intent: Intent, cx: &mut Context<Self>) -> Outcome {
        self.session.update(cx, |s, cx| s.handle(intent, cx))
    }

    /// The next page, unless one is on its way or all came.
    fn more(&mut self, cx: &mut Context<Self>) {
        let Some(query) = self.pages.now.next() else {
            return;
        };
        match self.intent(
            Intent::Directory(DirectoryIntent::FetchMembers { query }),
            cx,
        ) {
            Outcome::Sent(id) => self.pages.now.asked(id),
            // Refused before it went (a query too long): said as a failed page.
            _ => self.pages.now.refused(),
        }
        self.changed(cx);
    }

    /// The pages changed: the model is rebuilt from them.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.pages = Arc::new(self.pages.shown().clone());
        self.feed.set_args(args, feed, cx);
    }

    /// The typing paused, or Enter: the list starts again for what is typed, unless that is
    /// what it asked for last.
    fn find(&mut self, cx: &mut Context<Self>) {
        self.pause.cancel();
        let typed = self.field.read(cx).editor().read(cx).editor().plain_text();
        if typed.trim() == self.pages.now.query {
            return;
        }
        self.pages.start(MemberPages::new(self.workspace(), &typed));
        self.more(cx);
        if self.pages.now.asking().is_some() {
            // After delay-pending the field sways and "Searching…" is said.
            let session = self.session.downgrade();
            self.field.update(cx, |f, cx| {
                f.search_sent(
                    move |cx| {
                        let _ = session.update(cx, |s, cx| s.announce(w::SEARCHING, false, cx));
                    },
                    cx,
                );
            });
        } else {
            self.field.update(cx, |f, cx| f.search_answered(cx));
        }
    }

    /// The list asked for `range`: once the frame is done, [`MembersPanel::viewed`] (it can't
    /// while the list draws from the model), if they aren't the rows it knows. Each frame the
    /// list asks for its first row to measure it before the ones in view, so only the last
    /// asked for count: following both would move the model's window to and fro for good.
    fn drew(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if self.drawing.replace(range).is_some() {
            return;
        }
        let me = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = me.update(cx, |panel, cx| {
                if let Some(range) = panel.drawing.take()
                    && panel.drawn.as_ref() != Some(&range)
                {
                    panel.drawn = Some(range.clone());
                    panel.viewed(range, cx);
                }
            });
        });
    }

    /// The model's window follows to `range`, if it isn't in it.
    pub(crate) fn build_around(&mut self, range: &Range<usize>, cx: &mut Context<Self>) {
        let rows = &self.feed.model().rows;
        if range.start >= rows.start && range.end <= rows.start + rows.as_slice().len() {
            return;
        }
        let mut args = self.feed.memo().args().clone();
        let start = range.start.saturating_sub(RowWindow::MAX_ROWS / 4);
        args.window = RowWindow::new(start, RowWindow::MAX_ROWS);
        self.feed.set_args(args, feed, cx);
    }

    /// The rows in view moved: the model's window follows, the members in it are watched and
    /// their statuses asked for, and the next page comes as the end nears.
    fn viewed(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.build_around(&range, cx);
        let total = self.feed.model().rows.total;
        let people: Vec<PersonId> = self.feed.model().people.clone();
        if people != self.watched {
            self.watched.clone_from(&people);
            self.intent(
                Intent::Identity(IdentityIntent::FetchProfiles {
                    people: people.clone(),
                    again: false,
                }),
                cx,
            );
            self.intent(
                Intent::Identity(IdentityIntent::WatchPresenceFor {
                    watcher: WATCH,
                    people,
                }),
                cx,
            );
        }
        // One that failed is asked for again by Try again only.
        if range.end + LOAD_AHEAD >= total && !self.pages.now.failed() {
            self.more(cx);
        }
    }

    /// Opens member `index`'s profile beside `at`.
    pub(crate) fn open(
        &mut self,
        index: usize,
        at: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(MemberRow::Member(m)) = self.feed.model().rows.get(index) else {
            return;
        };
        let (person, workspace) = (m.person, self.workspace());
        self.current = Some(person);
        self.host.update(cx, |host, cx| {
            host.open_profile(person, Some(workspace), at, window, cx);
        });
        cx.notify();
    }
}

/// The minute moves on: the model is rebuilt for it (a status run out, do not disturb ended).
fn minutes(cx: &mut Context<MembersPanel>) -> Task<()> {
    cx.spawn(async move |panel, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until(None));
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let turned = panel.update(cx, |panel, cx| {
                let mut args = panel.feed.memo().args().clone();
                args.now_ms = Clock::current(cx).minute_ms();
                panel.feed.set_args(args, feed, cx);
            });
            if turned.is_err() {
                return;
            }
        }
    })
}

impl Render for MembersPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(MEMBERS_VIEW, cx);
        let model = self.feed.model().clone();
        let me = cx.weak_entity();
        let close = icon_button("members-close", Icon::X, w::CLOSE_MEMBERS)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(MembersEvent::Close)));
        let header = pane_header("members-title", model.title.clone(), 2)
            .kind(TitleKind::Pane)
            .child(close);
        let theme = cx.theme().clone();
        let s = &theme.space;
        let field = div()
            .px(s.s3)
            .pb(s.s2)
            .on_action(cx.listener(Self::move_into_list))
            .child(self.field.clone());
        let body: AnyElement = match model.state {
            ListState::Loading => skeleton(
                "members-loading",
                w::LOADING_MEMBERS,
                SkeletonShape::Rows(8),
            )
            .into_any_element(),
            ListState::Failed => screen_error(
                "members-failed",
                w::MEMBERS_FAILED,
                w::MEMBERS_FAILED_SENTENCE,
            )
            .focusable(&self.retry)
            .on_retry(cx.listener(|panel, _: &gpui::ClickEvent, _, cx| panel.more(cx)))
            .into_any_element(),
            ListState::Ready if model.total == 0 => {
                empty_state("members-empty", Icon::Users, w::NOBODY)
                    .sentence(w::NOBODY_SENTENCE)
                    .into_any_element()
            }
            ListState::Ready => self.list(&model, window, cx),
        };
        let more_failed = model.more_failed.then(|| {
            let me = me.clone();
            inline_error("members-more-failed", w::MEMBERS_MORE_FAILED).on_retry(move |_, _, cx| {
                let _ = me.update(cx, |panel, cx| panel.more(cx));
            })
        });
        div()
            .id("members")
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(field)
            .child(div().flex_1().min_h_0().child(body))
            .children(more_failed)
    }
}

impl MembersPanel {
    /// The list: one Tab stop whose current member screen readers follow.
    fn list(
        &mut self,
        model: &MemberListModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.list.is_focused(window);
        let me = cx.weak_entity();
        let on_member: OnMember = Rc::new(move |index, event, window, cx| {
            let at = Bounds::new(event.position(), size(Pixels::ZERO, Pixels::ZERO));
            let _ = me.update(cx, |panel, cx| panel.open(index, at, window, cx));
        });
        let rows = uniform_list(
            "member-rows",
            model.rows.total,
            cx.processor(move |panel: &mut Self, range: Range<usize>, _window, cx| {
                panel.drew(range.clone(), cx);
                let at = panel.current_index();
                let model = panel.feed.model();
                range
                    .map(|i| {
                        let current = focused && at == Some(i);
                        let tracked =
                            (at == Some(i)).then(|| panel.current_at.track().into_any_element());
                        member_rows::row(i, model.rows.get(i), current, tracked, &on_member, cx)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let list = div()
            .id("members-list")
            .key_context(ROVING)
            .track_focus(&self.list)
            .role(Role::List)
            // "Members": the count is the heading's (and the group's), not said a third time.
            .aria_label(SharedString::new_static(w::MEMBERS))
            .size_full()
            .on_action(cx.listener(|p, _: &SelectNext, _, cx| p.step(Step::By(1), cx)))
            .on_action(cx.listener(|p, _: &SelectPrev, _, cx| p.step(Step::By(-1), cx)))
            .on_action(cx.listener(|p, _: &SelectFirst, _, cx| p.step(Step::First, cx)))
            .on_action(cx.listener(|p, _: &SelectLast, _, cx| p.step(Step::Last, cx)))
            .on_action(cx.listener(|p, _: &SelectPageDown, _, cx| {
                p.step(Step::By(PAGE_ROWS), cx);
            }))
            .on_action(cx.listener(|p, _: &SelectPageUp, _, cx| {
                p.step(Step::By(-PAGE_ROWS), cx);
            }))
            .child(rows);
        div()
            .key_context(MEMBER_LIST)
            .on_action(cx.listener(Self::open_current))
            .size_full()
            .child(list)
            .into_any_element()
    }
}
