//! Sending (slices 6.1, 6.3): your message shows at once, sending (queued
//! while not connected); the reply makes it the real message. A send the
//! server refuses stays, failed, with why, until Retry (the same command
//! id, so the same idempotency key) or Discard. History paging is the
//! store's (`want_older`, …); its pages go at settle.

use kizuna_client_core::backend::{ChannelId, Moment, Refusal, WorkspaceId, messages};
use kizuna_client_store::LocalId;

use crate::{Engine, Outcome, requests};

impl Engine {
    /// [`crate::Intent::SendMessage`]: checked here first (the body rule,
    /// posting rights when the channel is known, someone to be its
    /// author), then sent and shown.
    pub(crate) fn send_message(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        text: &str,
        written_at_ms: i64,
        now: Moment,
    ) -> Outcome {
        let text = match messages::body(text) {
            Ok(text) => text,
            Err(why) => return Outcome::Refused(Refusal::Invalid(why.to_owned())),
        };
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
        let id = self.send(requests::send_message(channel, text.clone()), now);
        // Shows at settle ([`crate::Topic::Messages`]).
        Outcome::Posted(
            self.messages
                .asked_send(id, channel, text, author, written_at_ms),
        )
    }

    /// [`crate::Intent::RetryMessage`].
    pub(crate) fn retry_message(&mut self, local: LocalId, now: Moment) -> Outcome {
        let Some((id, command)) = self.messages.retry(local) else {
            return Outcome::Unchanged;
        };
        self.backend.resend(id, command, now);
        self.unanswered_now(id);
        Outcome::Done
    }
}
