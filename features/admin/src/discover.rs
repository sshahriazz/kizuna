//! Discover (slice 4.8; the rail's "Discover communities"): the main pane's page. Public
//! communities found by words (a search field), a fixed category and a language (selects),
//! a page at a time (Load more); one Tab stop for the cards (↑ ↓ between them), Enter or a
//! click opening a community's preview in place: its description, channels and whether
//! newcomers agree to rules first, with Join (or Open once joined) and Back (Esc).
//!
//! Joining asks the server; the community opens once it is in the person's list
//! ([`DiscoverEvent::Open`], which the app follows).
//!
//! Search as you type (docs/04 §7.2.1 `delay-search`): typing waits for a pause (the kit's
//! `Debounce`) before it asks, Enter asks at once, and the communities shown stay until the new
//! search's first page comes, so the list never turns into a skeleton between keystrokes.

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Render, Subscription, Window,
};
use kizuna_client_core::backend::{DirectoryReply, WorkspaceId, WorkspacePreview};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::admin::discover::{DiscoverArgs, DiscoverModel, DiscoverPages, Preview};
use kizuna_client_view::admin::{Answer, Loading, words as w};
use kizuna_client_view::kept::Kept;
use kizuna_session::{CommandId, Feed, Intent, Outcome, Reply, Session, SessionEvent, rendered};
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::avatar::{AvatarSize, Person};
use kizuna_ui_kit::badge::{TileSize, monogram};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::form::{Debounce, FormField, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text::{muted, secondary};
use kizuna_ui_kit::text_editor::TextEditorEvent;

use crate::names::DISCOVER_VIEW;

/// What Discover asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverEvent {
    /// Open this community (joined just now, or already).
    Open(WorkspaceId),
}

/// The Discover page.
pub struct DiscoverScreen {
    session: Entity<Session>,
    feed: Feed<DiscoverModel>,
    /// The pages for the words now, and those shown before while they are on their way.
    pages: Kept<DiscoverPages>,
    pause: Debounce,
    search: Entity<TextField>,
    cards: Entity<RovingList>,
    pub(crate) preview_asked: Option<CommandId>,
    pub(crate) join_asked: Option<CommandId>,
    /// Why the last join failed (the server's words), said under Join with Try again.
    pub(crate) join_failed: Option<SharedString>,
    category: FocusHandle,
    language: FocusHandle,
    more: FocusHandle,
    retry: FocusHandle,
    pub(crate) back: FocusHandle,
    pub(crate) join: FocusHandle,
    pub(crate) retry_preview: FocusHandle,
    pub(crate) retry_join: FocusHandle,
    root: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DiscoverEvent> for DiscoverScreen {}

fn feed(screen: &mut DiscoverScreen) -> &mut Feed<DiscoverModel> {
    &mut screen.feed
}

impl DiscoverScreen {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextField::search(w::FIND_COMMUNITY, cx));
        let editor = search.read(cx).editor().clone();
        let typed = cx.subscribe(
            &editor,
            |screen: &mut Self, _, event: &TextEditorEvent, cx| match event {
                TextEditorEvent::Changed => {
                    screen
                        .pause
                        .restart(cx, |screen, cx| screen.find(false, cx));
                }
                TextEditorEvent::Submit => {
                    screen.pause.cancel();
                    screen.find(false, cx);
                }
            },
        );
        let replies = cx.subscribe(&session, Self::heard);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut screen = Self {
            feed: Feed::new(&session, DiscoverArgs::default(), feed, cx),
            session,
            pages: Kept::new(DiscoverPages::default()),
            pause: Debounce::default(),
            search,
            cards: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            preview_asked: None,
            join_asked: None,
            join_failed: None,
            category: stop(cx),
            language: stop(cx),
            more: stop(cx),
            retry: stop(cx),
            back: stop(cx),
            join: stop(cx),
            retry_preview: stop(cx),
            retry_join: stop(cx),
            root: cx.focus_handle(),
            _subs: vec![typed, replies],
        };
        screen.find(true, cx);
        screen
    }

    /// Focus to the search field (the page opened).
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = self
            .search
            .read(cx)
            .editor()
            .read(cx)
            .focus_handle()
            .clone();
        window.focus(&handle, cx);
    }

    fn heard(&mut self, _: Entity<Session>, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.pages.now.replied(*id, result) {
            self.pages.answered();
            self.search.update(cx, |f, cx| f.search_answered(cx));
            self.changed(cx);
        } else if self.preview_asked == Some(*id) {
            self.preview_asked = None;
            let answer = match result {
                Ok(Reply::Directory(DirectoryReply::Preview(p))) => Answer::Got(p.clone()),
                _ => Answer::<WorkspacePreview>::Failed,
            };
            self.set_args(
                |a| {
                    if let Some((_, got)) = a.preview.as_mut() {
                        *got = answer;
                    }
                },
                cx,
            );
        } else if self.join_asked == Some(*id) {
            self.join_asked = None;
            let joined = self.feed.memo().args().joining;
            if let Err(e) = result {
                self.join_failed = Some(e.message().to_owned().into());
            }
            self.set_args(|a| a.joining = None, cx);
            if let (Ok(_), Some(id)) = (result, joined) {
                cx.emit(DiscoverEvent::Open(id));
            }
        }
    }

    fn set_args(&mut self, change: impl FnOnce(&mut DiscoverArgs), cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        change(&mut args);
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let pages = Arc::new(self.pages.shown().clone());
        self.set_args(|a| a.pages = pages, cx);
    }

    fn ask(&self, intent: DirectoryIntent, cx: &mut Context<Self>) -> Option<CommandId> {
        match self
            .session
            .update(cx, |s, cx| s.handle(Intent::Directory(intent), cx))
        {
            Outcome::Sent(id) => Some(id),
            _ => None,
        }
    }

    /// Starts again for the words, category and language as they are.
    fn find(&mut self, again: bool, cx: &mut Context<Self>) {
        let words = self.search.read(cx).editor().read(cx).editor().plain_text();
        let now = &self.pages.now;
        if !again && words.trim() == now.query {
            return;
        }
        let (category, language) = (now.category, now.language.clone());
        self.pages
            .start(DiscoverPages::new(&words, category, &language));
        self.more(cx);
        if !self.pages.now.failed() {
            self.search
                .update(cx, |field, cx| field.search_sent(|_| {}, cx));
        }
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        if let Some(query) = self.pages.now.next() {
            match self.ask(DirectoryIntent::DiscoverWorkspaces { query }, cx) {
                Some(id) => self.pages.now.asked(id),
                None => self.pages.now.refused(),
            }
        }
        self.changed(cx);
    }

    fn filter(&mut self, category: Option<usize>, language: Option<usize>, cx: &mut Context<Self>) {
        let model = self.feed.model();
        if let Some(c) = category.and_then(|i| model.categories.get(i)) {
            self.pages.now.category = c.0;
        }
        if let Some(l) = language.and_then(|i| model.languages.get(i)) {
            self.pages.now.language = l.0.to_owned();
        }
        self.find(true, cx);
    }

    pub(crate) fn open_preview(
        &mut self,
        id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.join_failed = None;
        self.preview_asked = self.ask(DirectoryIntent::PreviewWorkspace { workspace: id }, cx);
        let answer = if self.preview_asked.is_some() {
            Answer::Waiting
        } else {
            Answer::Failed
        };
        self.set_args(|a| a.preview = Some((id, answer)), cx);
        window.focus(&self.back, cx);
    }

    pub(crate) fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.feed.memo().args().preview.as_ref().map(|(id, _)| *id) else {
            return;
        };
        self.preview_asked = None;
        self.join_failed = None;
        self.set_args(|a| a.preview = None, cx);
        if let Some(i) = self.feed.model().cards.iter().position(|c| c.id == id) {
            self.cards
                .update(cx, |cards, cx| cards.focus(i, window, cx));
        }
    }

    /// Join (or Open, once joined) the previewed community; a failure is said under the
    /// button, with Try again.
    pub(crate) fn join(&mut self, preview: &Preview, cx: &mut Context<Self>) {
        if preview.card.as_ref().is_some_and(|c| c.joined) {
            cx.emit(DiscoverEvent::Open(preview.id));
            return;
        }
        let id = preview.id;
        let intent = Intent::Directory(DirectoryIntent::JoinWorkspace { workspace: id });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Sent(asked) => {
                self.join_asked = Some(asked);
                self.join_failed = None;
                self.set_args(|a| a.joining = Some(id), cx);
            }
            Outcome::Refused(why) => {
                self.join_failed = Some(why.message().to_owned().into());
                cx.notify();
            }
            _ => {}
        }
    }

    fn filters(&self, model: &DiscoverModel, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.weak_entity();
        let categories = select(
            "discover-category",
            w::CATEGORY,
            model.categories.iter().map(|(_, l)| option(*l)),
        )
        .value(Some(model.category))
        .focusable(&self.category)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |s, cx| s.filter(Some(i), None, cx));
        });
        let me = cx.weak_entity();
        let languages = select(
            "discover-language",
            w::LANGUAGE,
            model.languages.iter().map(|(_, l)| option(*l)),
        )
        .value(Some(model.language))
        .focusable(&self.language)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |s, cx| s.filter(None, Some(i), cx));
        });
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s2)
            .child(FormField::text("discover-search", &self.search))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(cx.theme().space.s2)
                    .child(categories)
                    .child(languages),
            )
            .into_any_element()
    }

    fn cards(
        &mut self,
        model: &DiscoverModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if model.cards.is_empty() {
            return empty_state("discover-none", Icon::Compass, w::NOTHING_FOUND)
                .into_any_element();
        }
        let labels: Vec<SharedString> = model
            .cards
            .iter()
            .map(|c| c.a11y_label.clone().into())
            .collect();
        self.cards.update(cx, |cards, cx| {
            if cards.labels() != labels.as_slice() {
                cards.set_labels(labels, cx);
            }
            cards.sync(window);
        });
        let items: Vec<AnyElement> = model
            .cards
            .iter()
            .enumerate()
            .map(|(i, card)| {
                let id = card.id;
                let detail = [
                    card.members.as_str(),
                    card.tags.as_str(),
                    card.description.as_str(),
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
                let item = list_item(("discover-card", i), card.name.clone())
                    .role(RowRole::Item)
                    .kind(RowKind::Tall)
                    .leading(
                        monogram(&Person::workspace(
                            &id.to_string(),
                            card.name.clone(),
                            card.icon_colour,
                        ))
                        .tile_size(TileSize::Avatar(AvatarSize::S32)),
                    )
                    .detail(detail)
                    .accessible_name(card.a11y_label.clone())
                    .focusable(&self.cards.read(cx).handle(i))
                    .on_click(cx.listener(move |s, _, window, cx| s.open_preview(id, window, cx)));
                let item = if card.joined {
                    item.end(secondary(w::JOINED))
                } else {
                    item
                };
                item.into_any_element()
            })
            .collect();
        keyed_keys(
            div()
                .id("discover-cards")
                .role(Role::ListBox)
                .aria_label(SharedString::new_static(w::DISCOVER))
                .flex()
                .flex_col()
                .children(items),
            Axis::Vertical,
            &self.cards,
        )
        .into_any_element()
    }
}

impl Render for DiscoverScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(DISCOVER_VIEW, cx);
        let model = self.feed.model().clone();
        let content: Vec<AnyElement> = if let Some(preview) = &model.preview {
            vec![self.preview(preview, cx)]
        } else {
            let filters = self.filters(&model, cx);
            let list = match model.state {
                Loading::Loading => {
                    skeleton("discover-loading", w::DISCOVER, SkeletonShape::Rows(4))
                        .into_any_element()
                }
                Loading::Failed => screen_error("discover-failed", w::LOADING_FAILED, "")
                    .focusable(&self.retry)
                    .on_retry(cx.listener(|s, _, _, cx| s.find(true, cx)))
                    .into_any_element(),
                Loading::Ready => {
                    let cards = self.cards(&model, window, cx);
                    let more = model.more.then(|| {
                        button("discover-more", w::LOAD_MORE)
                            .variant(ButtonStyle::Secondary)
                            .focusable(&self.more)
                            .on_click(cx.listener(|s, _, _, cx| s.more(cx)))
                    });
                    let more_failed = model.more_failed.then(|| {
                        inline_error("discover-more-failed", w::LOADING_FAILED)
                            .focusable(&self.retry)
                            .on_retry(cx.listener(|s, _, _, cx| s.more(cx)))
                    });
                    div()
                        .flex()
                        .flex_col()
                        .gap(cx.theme().space.s2)
                        .child(muted(model.count.clone()).readable("discover-count"))
                        .child(panel().child(cards))
                        .children(more_failed)
                        .children(more.map(|m| div().flex().child(m)))
                        .into_any_element()
                }
            };
            vec![
                secondary(w::DISCOVER_INTRO)
                    .readable("discover-intro")
                    .into_any_element(),
                filters,
                list,
            ]
        };
        div()
            .id("discover")
            .key_context("Discover")
            .track_focus(&self.root)
            .on_action(cx.listener(|s, _: &Dismiss, window, cx| s.close_preview(window, cx)))
            .size_full()
            .child(page_body("discover-body").children(content))
    }
}
