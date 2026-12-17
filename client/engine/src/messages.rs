//! Sending (slices 6.1, 6.3): your message shows at once, sending (queued
//! while not connected); the reply makes it the real message. A send the
//! server refuses stays, failed, with why, until Retry (the same command
//! id, so the same idempotency key) or Discard; one that failed in a way
//! that may pass goes again by itself first, staying *sending*
//! ([`crate::retry`]). Sends written while "Slow down" is on, or while an
//! earlier send to the channel waits to go again, wait their turn. A send
//! may be a reply, a thread reply also sent to the channel, or a forum's
//! new post (C22: [`SendOptions`]), and carry the files uploaded in its
//! channel's composer (F-C24): only files ready there go, and they leave
//! the uploads list as the send is queued. At most [`crate::OUTBOX_MAX`] wait,
//! kept across quitting once the host hands over a store (O4,
//! `kept_outbox`). History paging is the store's (`want_older`, …); its
//! pages go at settle.

use kizuna_client_core::backend::media::limits as media_rules;
use kizuna_client_core::backend::{
    ChannelId, Moment, Refusal, SendOptions, WorkspaceId, messages, words_to_send,
};
use kizuna_client_store::LocalId;

use crate::{Engine, Outcome, requests};

impl Engine {
    /// [`crate::Intent::SendMessage`] (with no `options`) and
    /// [`crate::MessagingIntent::Send`]: checked here first (the body
    /// rule, which lets a send with files have no words, or the formatting
    /// rules for `options.formatted`, sent as plain text if it is plain;
    /// what `options`
    /// carries; posting rights when the channel is known; its files ready
    /// in the channel's uploads; someone to be its author; room in the
    /// outbox), then sent, shown and kept. Its files leave the uploads
    /// list: the message carries them now.
    pub(crate) fn send_message(
        &mut self,
        workspace: Option<WorkspaceId>,
        channel: ChannelId,
        text: &str,
        mut options: SendOptions,
        written_at_ms: i64,
        now: Moment,
    ) -> Outcome {
        let has_files = !options.files.is_empty();
        let text = match words_to_send(text, options.formatted.take(), has_files) {
            Ok((text, formatted)) => {
                options.formatted = formatted;
                text
            }
            Err(why) => return Outcome::Refused(Refusal::Invalid(why.to_owned())),
        };
        if let Err(why) = options.check() {
            return Outcome::Refused(Refusal::Invalid(why.to_owned()));
        }
        // Posting rights as the engine knows them: a DM's are the server's to check; a
        // workspace channel's come from its list (the workspace named is only a hint: any
        // list holding the channel says).
        let known = if self.dms.get(channel).is_some() {
            None
        } else {
            let listed = |w: WorkspaceId| self.channels.get(w).and_then(|l| l.channel(channel));
            workspace
                .and_then(listed)
                .or_else(|| self.channels.workspaces().find_map(listed))
        };
        if known.is_some_and(|c| !c.can_post) {
            return Outcome::Refused(Refusal::Forbidden(messages::CANNOT_POST.to_owned()));
        }
        // The server's word for a file not ready, not the sender's, in
        // another channel or sent already.
        if !self.files_ready(channel, &options.files) {
            return Outcome::Refused(Refusal::Invalid(media_rules::NOT_READY.to_owned()));
        }
        let Some(author) = self.me_id() else {
            return Outcome::Refused(Refusal::NotSignedIn);
        };
        if !self.outbox_has_room(&text, &options) {
            return Outcome::Refused(Refusal::Invalid(crate::OUTBOX_FULL.to_owned()));
        }
        // Its files go with it: off the uploads list now.
        self.files_sent(&options.files, now);
        // Shows at settle ([`crate::Topic::Messages`]).
        let local = if let Some(behind_limit) = self.send_waits(channel, now) {
            // Behind "Slow down", or an earlier send to the channel that
            // failed: it goes in turn (`releasing`).
            let local =
                self.messages
                    .asked_send_with(None, channel, text, options, author, written_at_ms);
            self.wait_send(local, channel, None, behind_limit);
            local
        } else {
            let command = requests::send_message(channel, text.clone(), options.clone());
            let id = self.send(command, now);
            self.messages
                .asked_send_with(Some(id), channel, text, options, author, written_at_ms)
        };
        // Kept now, not at the next poll.
        self.keep_outbox_now();
        Outcome::Posted(local)
    }

    /// [`crate::Intent::RetryMessage`]: the same command again, built here
    /// (`requests`) from what the store kept, under its first id; one kept
    /// from an earlier run (O4) as a command of this one, under the key it
    /// was kept with.
    pub(crate) fn retry_message(&mut self, local: LocalId, now: Moment) -> Outcome {
        let Some(o) = self.messages.retry(local) else {
            return Outcome::Unchanged;
        };
        let (went_as, channel) = (o.command_id(), o.channel);
        let command = requests::send_message(channel, o.body.text().to_owned(), o.options.clone());
        // Like a new send: behind "Slow down", or an earlier send to the
        // channel waiting to go again, it waits its turn.
        if let Some(behind_limit) = self.send_waits(channel, now) {
            self.wait_send(local, channel, went_as, behind_limit);
            return Outcome::Done;
        }
        match went_as {
            Some(id) => self.resend(id, command, now),
            None => {
                let id = self.send_unsent(local, command, now);
                self.messages.sent_as(local, id);
            }
        }
        Outcome::Done
    }
}
