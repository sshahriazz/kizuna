//! What changes a forum, in one dialog slot (docs/04 §9.9 *Dialog and alert dialog*): **Edit
//! post** (its author, or who manages the forum: [`crate::edit`]), **Manage tags** (who manages
//! it: [`crate::tags`]), and pinning a post, which needs no dialog. The grid's cards and a
//! post's thread panel ask for them.
//!
//! A dialog waits for the server and closes once it took the change (the grid and the thread
//! follow by themselves); a refusal is said in it, where it happened, and it is usable again. A
//! pin the server took, or refused, is announced.

use gpui::{Context, Entity, FocusHandle, IntoElement, Render, Subscription, Window, div};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::forum::{ChannelId, tags, words};
use kizuna_session::{CommandId, Intent, Outcome as Answer, Session, SessionEvent};
use kizuna_ui_kit::overlay::{Dialog, Outcome, Slot};
use kizuna_ui_kit::prelude::*;

use crate::edit::PostForm;
use crate::tags::TagsForm;

/// The open dialog's form.
pub(crate) enum Form {
    Post(Entity<PostForm>),
    Tags(Entity<TagsForm>),
}

/// The forum dialogs' slot. Render it as the host root's last child.
pub struct ForumDialogs {
    pub(crate) session: Entity<Session>,
    pub(crate) slot: Slot<Dialog>,
    pub(crate) form: Option<Form>,
    /// The dialog's change on its way.
    asked: Option<CommandId>,
    /// Pins on their way, and what is said once they are in.
    pins: Vec<(CommandId, &'static str)>,
    _replies: Subscription,
}

impl ForumDialogs {
    /// The dialogs on `session`; `fallback` takes focus if what opened one is gone as it
    /// closes (the host's main pane).
    pub fn new(session: Entity<Session>, fallback: &FocusHandle, cx: &mut Context<Self>) -> Self {
        let replies = cx.subscribe(&session, |d: &mut Self, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, result) = event {
                let tags = d.asked == Some(*id) && matches!(d.form, Some(Form::Tags(_)));
                let refused = result.as_ref().err().map(|e| {
                    let why = if tags { tags::failed(e) } else { e.message() };
                    why.to_owned()
                });
                d.replied(*id, refused, cx);
            }
        });
        Self {
            session,
            slot: Slot::new(fallback),
            form: None,
            asked: None,
            pins: Vec::new(),
            _replies: replies,
        }
    }

    /// Whether a dialog is open (tests).
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.slot.is_open()
    }

    /// Pins `post`, or unpins it.
    pub fn pin(&mut self, post: ChannelId, pinned: bool, cx: &mut Context<Self>) {
        let change = kizuna_client_view::forum::pin(post, pinned);
        let intent = Intent::Conversation(ConversationIntent::UpdateForumPost { change });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Answer::Sent(id) => {
                let said = if pinned {
                    words::POST_PINNED
                } else {
                    words::POST_UNPINNED
                };
                self.pins.push((id, said));
            }
            Answer::Refused(why) => self.announce(why.message().to_owned().into(), true, cx),
            _ => {}
        }
    }

    fn announce(&self, said: SharedString, urgent: bool, cx: &mut Context<Self>) {
        self.session
            .update(cx, |s, cx| s.announce(said, urgent, cx));
    }

    /// A dialog is opening: nothing of the last one's is waited for.
    pub(crate) fn opening(&mut self, form: Form) {
        self.asked = None;
        self.form = Some(form);
    }

    /// Hands the engine the open dialog's change: busy until the server answers, or the
    /// refusal said in it.
    pub(crate) fn send(&mut self, change: ConversationIntent, cx: &mut Context<Self>) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        let intent = Intent::Conversation(change);
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Answer::Sent(id) => {
                self.asked = Some(id);
                Outcome::Busy
            }
            Answer::Refused(why) => {
                self.refused(why.message().to_owned().into(), cx);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// The server refused the open dialog's change: its form says why.
    fn refused(&self, why: SharedString, cx: &mut Context<Self>) {
        match &self.form {
            Some(Form::Post(form)) => form.update(cx, |f, cx| f.refused(why, cx)),
            Some(Form::Tags(form)) => form.update(cx, |f, cx| f.refused(why, cx)),
            None => {}
        }
    }

    /// Command `id` was answered: taken, or refused (why, in the server's words).
    fn replied(&mut self, id: CommandId, refused: Option<String>, cx: &mut Context<Self>) {
        if let Some(at) = self.pins.iter().position(|(pin, _)| *pin == id) {
            let (_, said) = self.pins.swap_remove(at);
            let urgent = refused.is_some();
            let said = refused.map_or(SharedString::new_static(said), SharedString::from);
            self.announce(said, urgent, cx);
            return;
        }
        if self.asked != Some(id) {
            return;
        }
        self.asked = None;
        let taken = refused.is_none();
        if let Some(why) = refused {
            self.refused(why.into(), cx);
        }
        if let Some(dialog) = self.slot.view().cloned() {
            dialog.update(cx, |d, cx| d.finish(taken, cx));
        }
    }

    /// Enter in a field did what Save does: `outcome` for the dialog, whose button didn't run
    /// it.
    pub(crate) fn entered(&self, outcome: Outcome, cx: &mut Context<Self>) {
        if outcome == Outcome::Close
            && let Some(dialog) = self.slot.view().cloned()
        {
            dialog.update(cx, |d, cx| d.finish(true, cx));
        }
    }
}

impl Render for ForumDialogs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().absolute().children(self.slot.render())
    }
}
