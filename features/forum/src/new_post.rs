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
//!   waiting for the connection, held for review, refused with Try again (focus on Close new
//!   post), Edit (its words back in the composer) and Discard (the title and tags stay, the
//!   composer is back with focus), or rejected by a moderator (Edit and Discard).
//!   When the server has it the panel asks to close ([`NewPostEvent::Posted`]).
//! - Closed before it was sent, the title and tags are kept for the next time (the words are
//!   the forum's draft); closed while a post is on its way or refused, that post shows over the
//!   form the next time ([`crate::waiting`]), so it is never out of reach.
//! - The host gives it the right panel's close-button focus (and names it); as the panel
//!   opens the host moves focus on to the Title field. Close new post asks the host to close
//!   the panel ([`NewPostEvent::Close`]), as ⌘. does; as the panel goes
//!   ([`NewPostPanel::leave`]) what was written is kept.

use std::rc::Rc;

use gpui::{AnyView, Context, Entity, EventEmitter, FocusHandle, Focusable as _, Subscription};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::forum::{
    ChannelId, ForumTagId, LocalId, NewPost, NewPostArgs, NewPostModel, PostState, WorkspaceId,
    words,
};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::text_editor::TextEditorEvent;

use crate::choose::{TagStops, tag_choices};
use crate::names::NEW_POST_VIEW;
use crate::waiting::{Stops, Waiting};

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

/// Puts the words of a post of yours on its way back into the composer.
pub type Restore = Rc<dyn Fn(LocalId, &mut App)>;

/// What the host makes for a new post (the feature crates never depend on one another).
pub struct PostViews {
    /// The composer writing to the forum (S5's), sending with what [`PostOf`] reads.
    pub composer: AnyView,
    /// The panel stops showing: the composer keeps its text and syncs it now.
    pub leave: Rc<dyn Fn(&mut App)>,
    /// Focuses the composer's field (it comes back after a Discard).
    pub focus: FocusIt,
    /// Whether the composer has nothing in it.
    pub empty: Rc<dyn Fn(&App) -> bool>,
    /// Puts the words of a post of yours on its way into the composer, in place of what it has.
    pub restore: Restore,
}

/// A new post in the right panel. Make it with `cx.new` and [`NewPostPanel::new`].
pub struct NewPostPanel {
    session: Entity<Session>,
    feed: Feed<NewPostModel>,
    title: Entity<TextField>,
    views: PostViews,
    tag_stops: TagStops,
    close: FocusHandle,
    /// The refused post's Tab stops.
    stops: Stops,
    /// The posts sent before, still on their way.
    pub(crate) waiting: Waiting,
    /// [`NewPostEvent::Posted`] went (once).
    posted: bool,
    _title_typed: Subscription,
}

impl EventEmitter<NewPostEvent> for NewPostPanel {}

fn feed(panel: &mut NewPostPanel) -> &mut Feed<NewPostModel> {
    &mut panel.feed
}

impl NewPostPanel {
    /// A new post in `forum` (of `workspace`), or the one being written there when the panel
    /// last closed, with the composer `views` makes from the
    /// [`PostOf`] it is handed (the host's to make); Close new post takes focus through
    /// `close`.
    pub fn new(
        session: &Entity<Session>,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        close: FocusHandle,
        views: impl FnOnce(PostOf, &mut Context<Self>) -> PostViews,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (args, written) = NewPostArgs::again(session.read(cx).engine(), forum, workspace);
        let feed = Feed::new(session, args, feed, cx);
        let title = cx.new(|cx| TextField::single_line(words::TITLE, cx));
        // Typing fixes the title: its error goes.
        let editor = title.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.type_text(&written, window, cx));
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
        // The server has the post: said once the change that brought it is done.
        cx.observe_self(|panel: &mut Self, cx| {
            if *panel.state() == PostState::Posted {
                panel.say_posted(cx);
            }
        })
        .detach();
        Self {
            session: session.clone(),
            feed,
            title,
            views,
            tag_stops: TagStops::default(),
            close,
            stops: Stops::new(cx),
            waiting: Waiting::default(),
            posted: false,
            _title_typed: title_typed,
        }
    }

    /// The forum it starts a post in.
    #[must_use]
    pub fn forum(&self) -> ChannelId {
        self.feed.memo().args().forum
    }

    /// Its workspace.
    #[must_use]
    pub fn workspace(&self) -> Option<WorkspaceId> {
        self.feed.memo().args().workspace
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

    pub(crate) fn model(&self) -> &NewPostModel {
        self.feed.model()
    }

    /// The post the form follows, once sent.
    pub(crate) fn sent_post(&self) -> Option<LocalId> {
        self.feed.memo().args().sent
    }

    pub(crate) const fn stops(&self) -> &Stops {
        &self.stops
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
            chosen: args.toggled(self.session.read(cx).engine(), tag),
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

    /// Try again: refused post `local` goes again (under the same key, so never twice). Try
    /// again gives way to "Posting…", so focus goes to Close new post.
    pub(crate) fn retry(&mut self, local: LocalId, window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::RetryMessage { local }, cx);
        });
        window.focus(&self.close, cx);
    }

    /// Discard: refused (or rejected) post `local` goes. The one just sent leaves its title and
    /// tags in the form, its composer back with focus; another's place goes to the Title field.
    pub(crate) fn discard(&mut self, local: LocalId, window: &mut Window, cx: &mut Context<Self>) {
        let ours = self.sent_post() == Some(local);
        self.drop_post(local, cx);
        if ours {
            (self.views.focus)(window, cx);
        } else {
            let title = self.title.focus_handle(cx);
            window.focus(&title, cx);
        }
    }

    /// Edit: refused post `local` comes back to the form (its title, tags and words) to be
    /// changed and sent as a new one. While the form has another post in it, it says so.
    pub(crate) fn edit_again(
        &mut self,
        local: LocalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sent_post() != Some(local) && !self.is_empty(cx) {
            self.waiting.blocked = Some(local);
            cx.notify();
            return;
        }
        let engine = self.session.read(cx).engine();
        let Some(post) = engine
            .messages()
            .outgoing_message(local)
            .and_then(|o| o.options.new_post.clone())
        else {
            return;
        };
        (self.views.restore)(local, cx);
        self.write_title(&post.title, window, cx);
        let args = NewPostArgs {
            chosen: post.tags,
            ..self.feed.memo().args().clone()
        };
        self.set_args(args, cx);
        self.drop_post(local, cx);
        let title = self.title.focus_handle(cx);
        window.focus(&title, cx);
    }

    /// Post `local` leaves the outbox; the form follows none if it was the one sent.
    fn drop_post(&mut self, local: LocalId, cx: &mut Context<Self>) {
        let args = self.feed.memo().args().clone();
        if args.sent == Some(local) {
            self.set_args(NewPostArgs { sent: None, ..args }, cx);
        }
        self.session.update(cx, |s, cx| {
            s.handle(Intent::DiscardMessage { local }, cx);
        });
    }

    /// Nothing is written in the form.
    fn is_empty(&self, cx: &App) -> bool {
        let args = self.feed.memo().args();
        args.sent.is_none()
            && args.chosen.is_empty()
            && self.title_text(cx).trim().is_empty()
            && (self.views.empty)(cx)
    }

    fn write_title(&self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.title.read(cx).editor().clone();
        editor.update(cx, |e, cx| {
            e.clear(window, cx);
            e.type_text(title, window, cx);
        });
    }

    /// The server has the post: the host closes the panel (once).
    fn say_posted(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.posted, true) {
            cx.emit(NewPostEvent::Posted);
        }
    }

    /// The panel closes or another takes its place: what is written is kept for the next time,
    /// the composer's text as the forum's draft, the title and tags on this device.
    pub fn leave(&self, cx: &mut Context<Self>) {
        let post = self.feed.memo().args().kept(&self.title_text(cx));
        let forum = self.forum();
        self.session.update(cx, |s, cx| {
            let keep = ConversationIntent::KeepNewPost { forum, post };
            s.handle(Intent::Conversation(keep), cx);
        });
        (self.views.leave)(cx);
    }
}

impl Render for NewPostPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(NEW_POST_VIEW, cx);
        let me = cx.weak_entity();
        let tags = tag_choices(
            "new-post",
            &self.feed.model().tags,
            &mut self.tag_stops,
            move |tag, cx| {
                let _ = me.update(cx, |panel, cx| panel.toggle_tag(tag, cx));
            },
            cx,
        );
        let waiting = self.waiting_list(cx);
        // The composer while writing, else where the post is.
        let line = self.sent_line(cx);
        let writing = line.is_none();
        let bottom = line.unwrap_or_else(|| self.views.composer.clone().into_any_element());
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
                    .children(waiting)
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
