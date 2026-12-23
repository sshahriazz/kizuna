//! Announcement channels (G152): everyone who sees one reads and reacts;
//! its access list says who posts. Making one is [`super::channels`]; who
//! may post is checked in SpiceDB on every send, as in any channel. Here:
//! a new channel's first access list, and what the people hearing of a new
//! one are told.

use std::collections::HashSet;

use kizuna_contract_conversation::{self as conv, ChannelKind};
use kizuna_module_access::{Change, Store};
use sqlx::PgConnection;
use uuid::Uuid;

use super::Workspaces;

/// The first access list of `channel` (in its workspace), just made by `by`
/// for `people` (private) or for everyone.
pub(super) async fn first_access(
    conn: &mut PgConnection,
    (ws, channel): (Uuid, Uuid),
    kind: ChannelKind,
    by: Uuid,
    people: Option<&[Uuid]>,
) -> Result<Vec<Change>, kizuna_module_access::Error> {
    match (people, kind) {
        (people, ChannelKind::Announcement) => {
            Store::new_announcement_channel(conn, ws, channel, by, people).await
        }
        (Some(people), _) => Store::new_private_channel(conn, ws, channel, by, people).await,
        (None, _) => Store::new_channel(conn, ws, channel, by).await,
    }
}

/// `audience` in two: those in `posting`, and the others. One look at each.
fn split(audience: &[Uuid], posting: &HashSet<Uuid>) -> (Vec<Uuid>, Vec<Uuid>) {
    audience.iter().partition(|p| posting.contains(p))
}

impl Workspaces {
    /// `audience` in two: those who may post in the channel `by` just made,
    /// and those who only read it. In a text channel or a forum everyone
    /// may; in an announcement channel its managers, its posters and the
    /// owner. Unknown (the database failed): nobody, until they next fetch
    /// their channels.
    pub async fn posts_in(
        &self,
        by: Uuid,
        made: &conv::Channel,
        audience: &[Uuid],
    ) -> (Vec<Uuid>, Vec<Uuid>) {
        if made.kind() != ChannelKind::Announcement {
            return (audience.to_vec(), Vec::new());
        }
        let nobody = || (Vec::new(), audience.to_vec());
        let (Ok(ws), Ok(channel)) = (
            Uuid::from_slice(&made.workspace_id),
            Uuid::from_slice(&made.id),
        ) else {
            return nobody();
        };
        let store = self.access.store();
        let posting = store.posting_among(ws, channel, audience).await;
        let (Ok(w), Ok(mut posting)) = (self.member(by, ws).await, posting) else {
            tracing::warn!(%channel, "who posts in a new channel wasn't read");
            return nobody();
        };
        posting.insert(w.owner_id);
        split(audience, &posting)
    }
}

#[cfg(test)]
#[path = "announcements_tests.rs"]
mod tests;
