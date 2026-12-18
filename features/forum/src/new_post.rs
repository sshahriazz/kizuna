//! Starting a post, in the right panel (9.5: a post is made by its first message, sent with
//! its title and some of the forum's tags): headed "New post" with the forum's name and Close
//! new post; the Title field, the forum's tags as toggles (up to five), then the composer the
//! host mounts (S5's, on the forum), which sends its message with the title and tags read
//! from here ([`PostOf`]).
//!
//! - A title that breaks the rule (empty, or too long) sends nothing: the host hears it from
//!   the composer and hands it to [`NewPostPanel::title_refused`], which marks the Title field
//!   with it and focuses it; typing clears it.
//! - Once sent ([`NewPostPanel::sent`]) the composer's place says where the post is: posting,
//!   waiting for the connection, held for review, refused with Try again and Discard (the
//!   title and tags stay; Discard drops the refused message and brings the composer back, with
//!   focus; Try again moves focus to Close new post), or rejected by a moderator (Discard
//!   only).
//!   When the server has it the panel asks to close ([`NewPostEvent::Posted`]).
//! - The host gives it the right panel's close-button focus (and names it); as the panel
//!   opens the host moves focus on to the Title field. Close new post asks the host to close
//!   the panel ([`NewPostEvent::Close`]), as ⌘. does; as the panel goes
//!   ([`NewPostPanel::leave`]) the composer's text is kept as the forum's draft.

use std::rc::Rc;

use gpui::{
    AnyView, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    Subscription,
};
use kizuna_client_view::forum::{
    ChannelId, ForumTagId, LocalId, NewPost, NewPostArgs, NewPostModel, PostState, WorkspaceId,
    words,
};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::form::{FormField, TextField, form_field};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::TextEditorEvent;

use crate::names::NEW_POST_VIEW;

/// The right panel's shortcut in the kit's registry (⌘.): Close new post shows its keys.
const TOGGLE_RIGHT_PANEL: &str = "shell.toggle-right-panel";

/// What the composer's sends start their post with, read as each goes, or why not (the title's
/// rule): the composer's `PostOf`, the same shape, so the host hands it over as it is.
pub type PostOf = Rc<dyn Fn(&App) -> Result<NewPost, &'static str>>;

/// What the panel asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewPostEvent {
    /// Close new post was pressed: close the right panel (the new post goes with it).
    Close,
    /// The server has the post: close the panel.
    Posted,
}

/// Focuses a view the host made (the composer's field).
pub type FocusIt = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the host makes for a new post (the feature crates never depend on one another).
pub struct PostViews {
    /// The composer writing to the forum (S5's), sending with what [`PostOf`] reads.
    pub composer: AnyView,
    /// The panel stops showing: the composer keeps its text and syncs it now.
    pub leave: Rc<dyn Fn(&mut App)>,
    /// Focuses the composer's field (it comes back after a Discard).
    pub focus: FocusIt,
}

/// A new post in the right panel. Make it with `cx.new` and [`NewPostPanel::new`].
pub struct NewPostPanel {
    session: Entity<Session>,
    feed: Feed<NewPostModel>,
    title: Entity<TextField>,
    views: PostViews,
    /// The tag toggles' Tab stops, one per tag shown so far.
    tag_stops: Vec<FocusHandle>,
    close: FocusHandle,
    retry: FocusHandle,
    discard: FocusHandle,
    /// [`NewPostEvent::Posted`] went (once).
    posted: bool,
    _title_typed: Subscription,
}

impl EventEmitter<NewPostEvent> for NewPostPanel {}

fn feed(panel: &mut NewPostPanel) -> &mut Feed<NewPostModel> {
    &mut panel.feed
}

impl NewPostPanel {
    /// A new post in `forum` (of `workspace`), with the composer `views` makes from the
    /// [`PostOf`] it is handed (the host's to make); Close new post takes focus through
    /// `close`.
    pub fn new(
        session: &Entity<Session>,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        close: FocusHandle,
        views: impl FnOnce(PostOf, &mut Context<Self>) -> PostViews,
        cx: &mut Context<Self>,
    ) -> Self {
        let feed = Feed::new(session, NewPostArgs::new(forum, workspace), feed, cx);
        let title = cx.new(|cx| TextField::single_line(words::TITLE, cx));
        // Typing fixes the title: its error goes.
        let editor = title.read(cx).editor().clone();
        let title_typed = cx.subscribe(&editor, |_, editor, event: &TextEditorEvent, cx| {
            if *event == TextEditorEvent::Changed {
                editor.update(cx, |e, cx| e.set_error(None, cx));
            }
        });
        let (me, engine_of) = (cx.weak_entity(), session.downgrade());
        let post_of: PostOf = Rc::new(move |cx: &App| {
            let (Some(panel), Some(session)) = (me.upgrade(), engine_of.upgrade()) else {
                return Err(words::POST_FAILED);
            };
            let panel = panel.read(cx);
            let engine = session.read(cx).engine();
            panel.feed.memo().args().post(engine, &panel.title_text(cx))
        });
        let views = views(post_of, cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let (retry, discard) = (stop(cx), stop(cx));
        focus::name_with(&retry, || "button:Try again".to_owned(), cx);
        focus::name_with(&discard, || format!("button:{}", words::DISCARD), cx);
        Self {
            session: session.clone(),
            feed,
            title,
            views,
            tag_stops: Vec::new(),
            close,
            retry,
            discard,
            posted: false,
            _title_typed: title_typed,
        }
    }

    /// The forum it starts a post in.
    #[must_use]
    pub fn forum(&self) -> ChannelId {
        self.feed.memo().args().forum
    }

    /// The tags chosen, in the order chosen (tests).
    #[must_use]
    pub fn chosen(&self) -> &[ForumTagId] {
        &self.feed.memo().args().chosen
    }

    /// Where the post is (tests).
    #[must_use]
    pub fn state(&self) -> &PostState {
        &self.feed.model().state
    }

    /// The Title field (tests, and focus as the panel opens).
    #[must_use]
    pub const fn title(&self) -> &Entity<TextField> {
        &self.title
    }

    /// The composer's view (tests).
    #[must_use]
    pub const fn composer(&self) -> &AnyView {
        &self.views.composer
    }

    /// The title as written.
    fn title_text(&self, cx: &App) -> String {
        let field = self.title.read(cx).editor().read(cx);
        field.editor().plain_text()
    }

    fn set_args(&mut self, args: NewPostArgs, cx: &mut Context<Self>) {
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// Chooses `tag` too, or not any more (at most five).
    pub fn toggle_tag(&mut self, tag: ForumTagId, cx: &mut Context<Self>) {
        let args = self.feed.memo().args();
        let args = NewPostArgs {
            chosen: args.toggled(tag),
            ..args.clone()
        };
        self.set_args(args, cx);
    }

    /// The composer sent the post's first message (`local` while it is on its way): the panel
    /// says where it is in the composer's place, focus on Close new post (the composer goes),
    /// and asks to close once the server has it.
    pub fn sent(&mut self, local: Option<LocalId>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(local) = local else {
            self.say_posted(cx);
            return;
        };
        window.focus(&self.close, cx);
        let args = NewPostArgs {
            sent: Some(local),
            ..self.feed.memo().args().clone()
        };
        self.set_args(args, cx);
    }

    /// The title broke its rule (`why`, the server's words): the Title field says so and takes
    /// focus.
    pub fn title_refused(
        &mut self,
        why: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.title.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(Some(why.into()), cx));
        let focus = self.title.focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// Try again: the refused post goes again (under the same key, so never twice); Try again
    /// gives way to "Posting…", so focus goes to Close new post.
    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(local) = self.feed.memo().args().sent {
            self.session.update(cx, |s, cx| {
                s.handle(Intent::RetryMessage { local }, cx);
            });
        }
        window.focus(&self.close, cx);
    }

    /// Discard: the refused (or rejected) message goes; the composer comes back with focus, the
    /// title and tags stay.
    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let args = self.feed.memo().args().clone();
        if let Some(local) = args.sent {
            self.session.update(cx, |s, cx| {
                s.handle(Intent::DiscardMessage { local }, cx);
            });
        }
        self.set_args(NewPostArgs { sent: None, ..args }, cx);
        (self.views.focus)(window, cx);
    }

    /// The server has the post: the host closes the panel (once).
    fn say_posted(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.posted, true) {
            cx.emit(NewPostEvent::Posted);
        }
    }

    /// The panel closes or another takes its place: the composer's text goes as the forum's
    /// draft now.
    pub fn leave(&self, cx: &mut Context<Self>) {
        (self.views.leave)(cx);
    }

    /// The tags as toggles, in a group named "Tags", with how many a post takes under them.
    fn tags(&mut self, cx: &mut Context<Self>) -> Option<FormField> {
        let model = self.feed.model();
        if model.tags.is_empty() {
            return None;
        }
        while self.tag_stops.len() < model.tags.len() {
            let stop = cx.focus_handle().tab_stop(true);
            self.tag_stops.push(stop);
        }
        let theme = cx.theme();
        let me = cx.weak_entity();
        let chips: Vec<AnyElement> = model
            .tags
            .iter()
            .zip(&self.tag_stops)
            .enumerate()
            .map(|(i, (tag, stop))| {
                let (id, me) = (tag.id, me.clone());
                let chip = filter_chip(("new-post-tag", i), tag.name.clone())
                    .toggle_state(tag.on)
                    .disabled(tag.disabled)
                    .focusable(stop)
                    .on_toggle(move |_, _, cx| {
                        let _ = me.update(cx, |panel, cx| panel.toggle_tag(id, cx));
                    });
                let chip = if tag.emoji.is_empty() {
                    chip
                } else {
                    chip.emoji(tag.emoji.clone())
                };
                chip.into_any_element()
            })
            .collect();
        let group = div()
            .id("new-post-tag-group")
            .role(Role::Group)
            .aria_label(SharedString::new_static(words::TAGS))
            .flex()
            .flex_wrap()
            .gap(theme.space.s1_5)
            .children(chips);
        Some(
            form_field("new-post-tags", words::TAGS)
                .control(group)
                .hint(words::TAGS_HINT),
        )
    }

    /// The composer's place: the composer while writing, else where the post is.
    fn bottom(&self, cx: &mut Context<Self>) -> AnyElement {
        let said = |id: &'static str, words: &'static str| {
            live(
                div()
                    .id(id)
                    .role(Role::Status)
                    .aria_label(SharedString::new_static(words))
                    .child(muted(words)),
                Politeness::Polite,
            )
            .into_any_element()
        };
        match &self.feed.model().state {
            PostState::Writing | PostState::Posted => {
                self.views.composer.clone().into_any_element()
            }
            PostState::Sending => said("new-post-posting", words::POSTING),
            PostState::Queued => said("new-post-queued", words::POST_QUEUED),
            PostState::Held => said("new-post-held", words::POST_HELD),
            PostState::Failed(why) => {
                let again = cx.weak_entity();
                let error = inline_error("new-post-failed", words::post_failed(why))
                    .focusable(&self.retry)
                    .on_retry(move |_, window, cx| {
                        let _ = again.update(cx, |panel, cx| panel.retry(window, cx));
                    });
                self.refused(error, cx)
            }
            // A moderator's no: nothing to try again, only Discard.
            PostState::Rejected(why) => {
                let error = inline_error("new-post-rejected", words::post_rejected(why));
                self.refused(error, cx)
            }
        }
    }

    /// A refused post's line (`error`), then Discard.
    fn refused(&self, error: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.weak_entity();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.s2)
            .child(error)
            .child(
                button("new-post-discard", words::DISCARD)
                    .variant(ButtonStyle::Soft)
                    .size(Size::Small)
                    .focusable(&self.discard)
                    .on_click(move |_, window, cx| {
                        let _ = me.update(cx, |panel, cx| panel.discard(window, cx));
                    }),
            )
            .into_any_element()
    }
}

impl Render for NewPostPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(NEW_POST_VIEW, cx);
        if self.feed.model().state == PostState::Posted {
            self.say_posted(cx);
        }
        let tags = self.tags(cx);
        let bottom = self.bottom(cx);
        let theme = std::sync::Arc::clone(cx.theme());
        let s = &theme.space;
        let place = self.feed.model().place.clone();
        let close = icon_button("new-post-close", Icon::X, words::CLOSE_NEW_POST)
            .shortcut(TOGGLE_RIGHT_PANEL)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(NewPostEvent::Close);
            }));
        let header = pane_header("new-post-heading", words::NEW_POST, 2).kind(TitleKind::Pane);
        let header = if place.is_empty() {
            header
        } else {
            header.subtitle("new-post-place", place)
        };
        let writing = self.feed.model().state == PostState::Writing;
        div()
            .id("new-post-panel")
            .size_full()
            .flex()
            .flex_col()
            .child(header.child(close))
            .child(
                div()
                    .id("new-post-fields")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(s.s4)
                    .p(s.s4)
                    .child(FormField::text("new-post-title-field", &self.title))
                    .children(tags),
            )
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .border_t(theme.line.divider)
                    .border_color(theme.colors.border_subtle)
                    .when(!writing, |el| el.p(s.s4))
                    .child(bottom),
            )
    }
}
