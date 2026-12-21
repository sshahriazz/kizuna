//! Sending and the modes: Enter sends the text and the tray's files (as a reply in reply
//! mode), or saves an edit; the message shows at once from the engine's outbox. Reply and edit
//! modes, ↑ to edit your last message, Esc to leave a mode.

use gpui::{Context, SharedString, Window};
use kizuna_client_view::composer::wire::{self, Names};
use kizuna_client_view::composer::{ComposerModel, Mode, StatusKind, words};
use kizuna_session::{
    ChannelId, Engine, Intent, MessageId, MessageKind, MessagingIntent, Outcome, PersonId,
    WorkspaceId,
};

use crate::view::{ComposerEvent, ComposerView};

/// Names for a message's chips, as the engine knows them.
struct Known<'e> {
    engine: &'e Engine,
    workspace: Option<WorkspaceId>,
}

impl Names for Known<'_> {
    fn person(&self, id: PersonId) -> String {
        self.engine.people().name(id)
    }

    /// The workspace's channel; in a DM (no workspace), whichever workspace lists it.
    fn channel(&self, id: ChannelId) -> Option<String> {
        let channels = self.engine.channels();
        let named = |workspace: WorkspaceId| {
            channels
                .get(workspace)
                .and_then(|list| list.channels.iter().find(|c| c.id == id))
                .map(|c| c.name.clone())
        };
        match self.workspace {
            Some(workspace) => named(workspace),
            None => channels.workspaces().find_map(named),
        }
    }
}

/// What Enter finds in the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    /// No text and no files: Enter does nothing.
    Nothing,
    /// A file still on its way (uploading, or its preview still being made): refused, said.
    NotReady,
    /// Text, and every file uploaded: it sends.
    Ready,
}

/// What Enter finds: `empty` text, the engine's uploads (`has_files`, `settled`), and files
/// picked whose previews are still being made (`preparing`, the composer's own).
pub(crate) const fn holds(empty: bool, has_files: bool, settled: bool, preparing: bool) -> Holds {
    if empty && !has_files && !preparing {
        Holds::Nothing
    } else if !settled || preparing {
        Holds::NotReady
    } else {
        Holds::Ready
    }
}

impl ComposerView {
    /// Hands the engine `intent`.
    pub(crate) fn intent(&self, intent: Intent, cx: &mut Context<Self>) -> Outcome {
        self.session.update(cx, |s, cx| s.handle(intent, cx))
    }

    /// Says what the engine refused, over the frame.
    fn refuse(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.refused = Some(why.into());
        cx.notify();
    }

    /// Enter (or Send, or Save): sends the text and the files, or saves the edit.
    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) {
        let (Some(args), Some(model)) = (self.args(), self.model().cloned()) else {
            return;
        };
        if model.read_only.is_some() {
            return;
        }
        let text = self.text(cx);
        if let Mode::Edit(message) = args.mode {
            // Unchanged: nothing to save, editing just ends.
            let unchanged = self
                .book
                .edit_from
                .as_ref()
                .is_some_and(|from| from.clone().trimmed() == text.clone().trimmed());
            if unchanged {
                self.stop_editing(cx);
                return;
            }
            let intent = wire::edit(args.edit_in.unwrap_or(args.channel), message, &text);
            match self.intent(intent, cx) {
                Outcome::Refused(why) => self.refuse(why.message().to_owned(), cx),
                _ => self.stop_editing(cx),
            }
            return;
        }
        // Files still being prepared (their previews) are files, not ready yet.
        let preparing = self.preparing.in_channel(args.channel).next().is_some();
        let holds = holds(text.is_empty(), model.has_files, model.settled, preparing);
        if holds == Holds::Nothing {
            return;
        }
        if let Some(status) = model.status.as_ref().filter(|s| s.kind == StatusKind::Slow) {
            self.refuse(status.spoken.clone(), cx);
            return;
        }
        if holds == Holds::NotReady {
            self.refuse(words::FILES_NOT_READY, cx);
            return;
        }
        let files = self.session.read(cx).uploads().ready_files(args.channel);
        let reply_to = match args.mode {
            Mode::Reply(message) => Some(message),
            _ => None,
        };
        let written_at_ms = (self.wall)(cx);
        let mut intent = wire::send(
            args.workspace,
            args.channel,
            &text,
            files,
            reply_to,
            written_at_ms,
        );
        // A thread's reply, also to its channel (the engine ignores it elsewhere); in a forum,
        // a new post's first message with its title and tags (S16).
        if let Intent::Messaging(MessagingIntent::Send { options, .. }) = &mut intent {
            options.also_to_channel = self.also_to_channel;
            match self.new_post.as_ref().map(|post| post(cx)).transpose() {
                Ok(post) => options.new_post = post,
                Err(why) => {
                    cx.emit(ComposerEvent::PostRefused(why));
                    return;
                }
            }
        }
        match self.intent(intent, cx) {
            Outcome::Refused(why) => self.refuse(why.message().to_owned(), cx),
            outcome => {
                let local = match outcome {
                    Outcome::Posted(local) => Some(local),
                    _ => None,
                };
                self.refused = None;
                // The composer took it: the plane nudges along its heading (§8.6).
                self.send_icon.update(cx, |icon, cx| icon.sent(cx));
                self.sent(args.channel, cx);
                self.set_mode(Mode::Write, cx);
                cx.emit(ComposerEvent::Sent(local));
            }
        }
    }

    /// Writes a reply to `message`: the reply bar shows, and the field takes focus.
    pub fn reply_to(&mut self, message: MessageId, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode(), Mode::Edit(_)) {
            self.stop_editing(cx);
        }
        self.set_mode(Mode::Reply(message), cx);
        self.focus(window, cx);
    }

    /// Edits `message` (yours): its words in the field, the draft set aside, "Save" for Send.
    /// False if it can't be edited here: not a text message, or its words mention a role,
    /// @here or @channel, or a channel not known here (saving would turn them into plain words).
    pub fn edit(
        &mut self,
        message: MessageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.edit_in(None, message, window, cx)
    }

    /// Edits `message` of yours in `channel` (`None`: this composer's own), as [`Self::edit`]:
    /// a thread's composer edits its root, which is in the thread's channel.
    pub fn edit_in(
        &mut self,
        channel: Option<ChannelId>,
        message: MessageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(args) = self.args() else {
            return false;
        };
        let edit_in = channel.filter(|c| *c != args.channel);
        let text = {
            let engine = self.session.read(cx).engine();
            let body = engine
                .messages()
                .get(edit_in.unwrap_or(args.channel))
                .iter()
                .find(|m| m.id == message)
                .and_then(|m| match &m.kind {
                    MessageKind::Text(body) => Some(body.clone()),
                    _ => None,
                });
            let names = Known {
                engine,
                workspace: args.workspace,
            };
            body.filter(|body| wire::editable(body.form(), &names))
                .map(|body| wire::fragment(body.form(), &names))
        };
        let Some(text) = text else {
            return false;
        };
        if matches!(args.mode, Mode::Edit(_)) {
            self.set_text(&text, cx);
        } else {
            self.book.before_edit = Some(args.mode);
            self.set_aside(&text, cx);
        }
        self.book.edit_from = Some(text);
        self.set_mode_in(Mode::Edit(message), edit_in, cx);
        self.focus(window, cx);
        true
    }

    /// Edit mode ends (saved, or Esc): the draft set aside comes back, and the mode it started
    /// from (a reply goes on being one).
    fn stop_editing(&mut self, cx: &mut Context<Self>) {
        let back = self.book.before_edit.take().unwrap_or_default();
        self.set_mode(back, cx);
        self.give_back(cx);
    }

    /// Leaves reply or edit mode (Esc, the bar's `x`); false if writing already.
    pub(crate) fn cancel_mode(&mut self, cx: &mut Context<Self>) -> bool {
        match self.mode() {
            Mode::Write => false,
            Mode::Reply(_) => {
                self.set_mode(Mode::Write, cx);
                true
            }
            Mode::Edit(_) => {
                self.stop_editing(cx);
                true
            }
        }
    }

    /// ↑ in an empty field (writing or replying): edits your last message; false if it can't.
    pub(crate) fn edit_last(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if matches!(self.mode(), Mode::Edit(_)) || !self.editor.read(cx).editor().is_empty() {
            return false;
        }
        let Some(last) = self.model().and_then(|m| m.last_mine) else {
            return false;
        };
        self.edit(last, window, cx)
    }

    /// The message a mode named is gone: back to writing.
    pub(crate) fn mode_gone(&mut self, cx: &mut Context<Self>) {
        if self.model().is_some_and(|m: &ComposerModel| m.mode_gone) {
            self.cancel_mode(cx);
        }
    }

    /// The field takes focus.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.editor.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_still_being_prepared_holds_the_send() {
        // Text with a file still preparing: refused, never sent without it.
        assert_eq!(holds(false, false, true, true), Holds::NotReady);
        assert_eq!(holds(false, true, true, true), Holds::NotReady);
        // Only a preparing file, no text: refused and said, not silently nothing.
        assert_eq!(holds(true, false, true, true), Holds::NotReady);
    }

    #[test]
    fn enter_sends_only_what_is_ready() {
        assert_eq!(holds(true, false, true, false), Holds::Nothing);
        assert_eq!(holds(false, false, true, false), Holds::Ready);
        assert_eq!(holds(true, true, true, false), Holds::Ready);
        assert_eq!(holds(true, true, false, false), Holds::NotReady);
    }
}
