//! Your sends' keys on your own messages as you read them (O7; docs/02
//! §9.1): a page or a resync marks each message the reader sent with the
//! idempotency key its send came with (`Message.idempotency_key`), while
//! the server keeps the key (6.3), so their app knows its send landed even
//! when every answer to it was lost. Nobody else's copy carries one: the
//! keys are read by the reader's own id, and only for messages they
//! wrote. Live, the sender's own `message_posted` carries it
//! (`gateway/channels.rs`).

use std::collections::HashMap;

use kizuna_contract_messaging as contract;
use uuid::Uuid;

use super::{Error, Workspaces};

impl Workspaces {
    /// Marks what is `principal`'s in `messages`, read for them: their
    /// reactions (7.3, `mark_mine`) and, on the messages they sent, the
    /// keys their sends went with (O7). The two reads go at once; a page
    /// whose keys can't be read goes without them (logged).
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn mark_own(
        &self,
        principal: Uuid,
        messages: &mut [contract::ChatMessage],
    ) -> Result<(), Error> {
        let me = principal.as_bytes().as_slice();
        let sent: Vec<Uuid> = messages
            .iter()
            .filter(|m| m.author_id == me)
            .filter_map(|m| Uuid::from_slice(&m.id).ok())
            .collect();
        let (reactions, keys) = tokio::join!(
            self.mark_mine(principal, messages),
            self.idempotency.sent_with(principal, &sent)
        );
        reactions?;
        let keys: HashMap<Uuid, Uuid> = match keys {
            Ok(keys) => keys.into_iter().collect(),
            Err(e) => {
                tracing::warn!(error = %e, "send keys couldn't be read: the page goes without them");
                return Ok(());
            }
        };
        if keys.is_empty() {
            return Ok(());
        }
        for m in messages.iter_mut() {
            if let Some(key) = Uuid::from_slice(&m.id).ok().and_then(|id| keys.get(&id)) {
                m.idempotency_key = key.as_bytes().to_vec();
            }
        }
        Ok(())
    }
}
