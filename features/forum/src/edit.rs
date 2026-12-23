//! Edit post (docs/04 §9.10; the server's rules, slice 9.5): a post's title and tags, for its
//! author or who manages the forum. Save sends what this person changed (what someone else
//! changed meanwhile stays); nothing changed, it closes. A title that breaks the rule is marked,
//! and nothing goes.

use gpui::{Context, Entity, Focusable as _, Subscription};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::forum::{ChannelId, EditPostArgs, EditPostModel, ForumTagId, words};
use kizuna_session::{Feed, Session, rendered};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;

use crate::ForumDialogs;
use crate::choose::{TagStops, tag_choices};
use crate::dialogs::Form;
use crate::names::EDIT_POST_VIEW;

/// The dialog's form.
pub struct PostForm {
    session: Entity<Session>,
    feed: Feed<EditPostModel>,
    title: Entity<TextField>,
    stops: TagStops,
    _typed: Subscription,
}

fn feed(form: &mut PostForm) -> &mut Feed<EditPostModel> {
    &mut form.feed
}

impl PostForm {
    fn new(
        session: &Entity<Session>,
        args: EditPostArgs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::single_line(words::TITLE, cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.type_text(&args.title, window, cx));
        // Typing fixes the title: its error goes.
        let typed = cx.subscribe(&editor, |_, editor, event: &TextEditorEvent, cx| {
            if *event == TextEditorEvent::Changed {
                editor.update(cx, |e, cx| e.set_error(None, cx));
            }
        });
        Self {
            session: session.clone(),
            feed: Feed::new(session, args, feed, cx),
            title: field,
            stops: TagStops::default(),
            _typed: typed,
        }
    }

    /// The Title field (tests).
    #[must_use]
    pub const fn title(&self) -> &Entity<TextField> {
        &self.title
    }

    /// Chooses `tag` too, or not any more (at most five).
    pub fn toggle_tag(&mut self, tag: ForumTagId, cx: &mut Context<Self>) {
        let args = self.feed.memo().args();
        let args = EditPostArgs {
            chosen: args.toggled(self.session.read(cx).engine(), tag),
            ..args.clone()
        };
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// The change didn't go (the title's rule, or the server's refusal): said under the title.
    pub(crate) fn refused(&self, why: SharedString, cx: &mut Context<Self>) {
        let editor = self.title.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(Some(why), cx));
    }

    fn text(&self, cx: &App) -> String {
        self.title.read(cx).editor().read(cx).editor().plain_text()
    }
}

impl Render for PostForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(EDIT_POST_VIEW, cx);
        let me = cx.weak_entity();
        let tags = tag_choices(
            "edit-post",
            &self.feed.model().tags,
            &mut self.stops,
            move |tag, cx| {
                let _ = me.update(cx, |form, cx| form.toggle_tag(tag, cx));
            },
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .child(FormField::text("edit-post-title", &self.title))
            .children(tags)
    }
}

impl ForumDialogs {
    /// "Edit post": post `post` of `forum`; nothing if the post isn't known here.
    pub fn edit(
        &mut self,
        forum: ChannelId,
        post: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let known = EditPostArgs::of(self.session.read(cx).engine(), forum, post);
        let Some(args) = known else {
            return;
        };
        let session = self.session.clone();
        let form = cx.new(|cx| PostForm::new(&session, args, window, cx));
        let field = form.read(cx).title.clone();
        let (editor, first) = (field.read(cx).editor().clone(), field.focus_handle(cx));
        let entered = cx.subscribe(&editor, |d, _, event: &TextEditorEvent, cx| {
            if *event == TextEditorEvent::Submit {
                let outcome = d.save_post(cx);
                d.entered(outcome, cx);
            }
        });
        self.opening(Form::Post(form.clone()));
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                Dialog::new(words::EDIT_POST, cx)
                    .body(move |_, _| form.clone().into_any_element())
                    .actions(
                        [
                            dialog_action("edit-post-cancel", words::CANCEL),
                            dialog_action("edit-post-save", words::SAVE)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.save_post(cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first)
            },
            window,
            cx,
        );
        self.slot.keep(entered);
    }

    /// Edit post's Save.
    fn save_post(&mut self, cx: &mut Context<Self>) -> Outcome {
        let Some(Form::Post(form)) = &self.form else {
            return Outcome::Stay;
        };
        let form = form.clone();
        let change = {
            let f = form.read(cx);
            let engine = self.session.read(cx).engine();
            f.feed.memo().args().change(engine, &f.text(cx))
        };
        match change {
            Ok(Some(change)) => self.send(ConversationIntent::UpdateForumPost { change }, cx),
            Ok(None) => Outcome::Close,
            Err(why) => {
                form.update(cx, |f, cx| f.refused(why.into(), cx));
                Outcome::Stay
            }
        }
    }

    /// Edit post's form, while it is open (tests).
    #[must_use]
    pub fn post_form(&self) -> Option<&Entity<PostForm>> {
        match &self.form {
            Some(Form::Post(form)) if self.slot.is_open() => Some(form),
            _ => None,
        }
    }
}
