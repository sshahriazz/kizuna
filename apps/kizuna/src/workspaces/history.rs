//! History (slice 6.2; docs/03 §5.5, §5.9): a page of a channel's
//! messages, opened for the reader.
//!
//! - **Who may read:** `see` on the channel (decision cache; fail closed).
//!   No such channel and no permission get the same answer
//!   (`CANNOT_READ`), so a channel can't be probed.
//! - **The page** comes from messaging (`Messaging::page`: the newest,
//!   before or after a seq, around a seq or a message), at most
//!   `HISTORY_PAGE_MAX` messages, opened as [`super::opening`] says, with
//!   the originals its replies quote that aren't in it (7.2:
//!   `History.quoted`), in the same key load, the reader's own reactions
//!   marked (7.3) and their own messages with the keys their sends went
//!   with (O7, [`super::sent_keys`]), its threads' summaries (9.3:
//!   `History.threads`, one read of their heads), and which of its
//!   messages the reader saved, done ones too (7.5: `History.saved`, one
//!   read on the saved items' key, alongside the summaries), and which of
//!   its threads the reader follows (G107: `History.followed`, their
//!   roots, one read on the follows' key, alongside too).
//! - **A thread** is read as any channel, with its parent's permission.
//!
//! The joiner's own devices may miss the head of their "joined" message
//! (6.1: who hears is checked against SpiceDB, which learns of the join a
//! moment later); the next page read shows it.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, fetch_history::Anchor as Asked};
use kizuna_module_access::Question;
use kizuna_module_messaging::Anchor;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// The page size asked for, as served: 0 means the most.
fn page_size(asked: u32) -> usize {
    let max = contract::HISTORY_PAGE_MAX;
    let n = if asked == 0 { max } else { asked.min(max) };
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// A seq from the wire (u64) as stored (i64); past the largest is the
/// largest.
fn seq(s: u64) -> i64 {
    i64::try_from(s).unwrap_or(i64::MAX)
}

/// The anchor asked for; none set reads the newest.
fn anchor(asked: Option<&Asked>) -> Result<Anchor, Error> {
    Ok(match asked {
        None | Some(Asked::Latest(_)) => Anchor::Latest,
        Some(Asked::BeforeSeq(s)) => Anchor::Before(seq(*s)),
        Some(Asked::AfterSeq(s)) => Anchor::After(seq(*s)),
        Some(Asked::AroundSeq(s)) => Anchor::Around(seq(*s)),
        Some(Asked::AroundId(id)) => {
            Anchor::AroundId(Uuid::from_slice(id).map_err(|_| Error::Invalid(MALFORMED.into()))?)
        }
    })
}

impl Workspaces {
    /// A page of `asked`'s channel for `principal`, opened.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANNOT_READ`) without
    /// see or for no such channel; `NotFound` (`NO_SUCH_MESSAGE`) for an
    /// `around_id` not in the channel; `Down` when keys can't be had (not
    /// set up, or OpenBao down and a key not cached); `Unavailable` when a
    /// module fails.
    pub async fn fetch_history(
        &self,
        principal: Uuid,
        asked: &contract::FetchHistory,
    ) -> Result<contract::History, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let anchor = anchor(asked.anchor.as_ref())?;
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        };
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace: place.workspace(),
                    channel: self.asked_of(channel),
                    permission: ChannelPermission::View,
                },
            )
            .await;
        if !may {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        let page = self
            .messaging
            .page(channel, anchor, page_size(asked.limit))
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(contract::NO_SUCH_MESSAGE.into()))?;
        let (mut messages, quoted) = self.open_with_quoted(page.messages).await?;
        self.mark_own(principal, &mut messages).await?;
        // The summaries of its threads (9.3), one read for all; which of
        // its messages the reader saved (7.5), one read; and which of its
        // threads they follow (G107), one read: together.
        let shown: Vec<&contract::ChatMessage> = messages.iter().collect();
        let (threads, saved, followed) = tokio::try_join!(
            self.summaries_of(&shown),
            self.saved_marks(principal, &shown),
            self.followed_marks(principal, &shown)
        )?;
        Ok(contract::History {
            messages,
            more_before: page.more_before,
            more_after: page.more_after,
            last_seq: u64::try_from(page.last_seq).unwrap_or(0),
            quoted,
            threads,
            saved,
            followed: followed.into_iter().map(|(_, root)| root).collect(),
        })
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
