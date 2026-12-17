//! Sending (slices 6.1, 6.3): your message shows at once, sending (queued
//! while not connected); the reply makes it the real message. A send the
//! server refuses stays, failed, with why, until Retry (the same command
//! id, so the same idempotency key) or Discard; one that failed in a way
//! that may pass goes again by itself first, staying *sending*
//! ([`crate::retry`]). Sends written while "Slow down" is on, or while an
//! earlier send to the channel waits to go again, wait their turn. A send
//! may be a reply, a thread reply also sent to the channel, or a forum's
//! new post (C22: [`SendOptions`]). At most [`crate::OUTBOX_MAX`] wait,
//! kept across quitting once the host hands over a store (O4,
//! `kept_outbox`). History paging is the store's (`want_older`, …); its
//! pages go at settle.

use kizuna_client_core::backend::{ChannelId, Moment, Refusal, SendOptions, WorkspaceId, messages};
use kizuna_client_store::LocalId;

use crate::{Engine, Outcome, requests};

impl Engine {
    /// [`crate::Intent::SendMessage`] (with no `options`) and
    /// [`crate::MessagingIntent::Send`]: checked here first (the body
    /// rule, what `options` carries, posting rights when the channel is
    /// known, someone to be its author, room in the outbox), then sent,
    /// shown and kept.
    pub(crate) fn send_message(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        text: &str,
        options: SendOptions,
        written_at_ms: i64,
        now: Moment,
    ) -> Outcome {
        let text = match messages::body(text) {
            Ok(text) => text,
            Err(why) => return Outcome::Refused(Refusal::Invalid(why.to_owned())),
        };
        if let Err(why) = options.check() {
            return Outcome::Refused(Refusal::Invalid(why.to_owned()));
        }
        let known = self
            .channels
            .get(workspace)
            .and_then(|l| l.channel(channel));
        if known.is_some_and(|c| !c.can_post) {
            return Outcome::Refused(Refusal::Forbidden(messages::CANNOT_POST.to_owned()));
        }
        let Some(author) = self.me_id() else {
            return Outcome::Refused(Refusal::NotSignedIn);
        };
        if !self.outbox_has_room(&text, &options) {
            return Outcome::Refused(Refusal::Invalid(crate::OUTBOX_FULL.to_owned()));
        }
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
