//! The channel event log (slice 2.4; ADR 035, docs/03 §5.5 and §7):
//! `messaging.channel_events`, one row per change to a channel, with the
//! change's `seq`, kept 7 days in daily partitions. A reconnecting client
//! that missed changes gets them from here in one round trip
//! ([`Messaging::deltas`](crate::Messaging::deltas)).
//!
//! Today every change is a new message ([`EventKind::Created`]), written by
//! [`Messaging::post`](crate::Messaging::post) in its statement; its row
//! carries no payload, as the message row (same channel and seq) holds the
//! content, so the ciphertext isn't written twice. Reactions (7.3), edits
//! and deletes (7.1), a thread starting (9.3), pins and unpins (7.5) and
//! link cards (11.3) point at the message they changed, whose row is as it
//! is now.
//!
//! The partitions are made ahead and dropped after `keep_days` by
//! [`maintain`], which the server runs every hour (the app role may not
//! create tables, so it calls a `SECURITY DEFINER` function that does only
//! this).

use sqlx::PgPool;

use crate::Error;

/// What a change to a channel was (`channel_events.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A new message (its row in `messages` has the same seq).
    Created,
    /// A message's reactions changed (7.3): its row (by `message_id`) has
    /// the counts now.
    Reacted,
    /// A message's words changed (7.1): its row has them now.
    Edited,
    /// A message was deleted (7.1): its row is a tombstone now.
    Deleted,
    /// A message got a thread (9.3): its row has the thread's id now.
    Threaded,
    /// A message was pinned (7.5): its row has the flag now.
    Pinned,
    /// A message was unpinned (7.5).
    Unpinned,
    /// A message's link cards came or changed (11.3): its row has the
    /// flag, and `link_cards` its cards, now.
    LinkCards,
}

impl EventKind {
    #[must_use]
    pub const fn as_db(self) -> i16 {
        match self {
            Self::Created => 1,
            Self::Reacted => 2,
            Self::Edited => 3,
            Self::Deleted => 4,
            Self::Threaded => 5,
            Self::Pinned => 6,
            Self::Unpinned => 7,
            Self::LinkCards => 8,
        }
    }

    /// `None` for a kind this build doesn't know (a newer node wrote it).
    #[must_use]
    pub const fn from_db(code: i16) -> Option<Self> {
        match code {
            1 => Some(Self::Created),
            2 => Some(Self::Reacted),
            3 => Some(Self::Edited),
            4 => Some(Self::Deleted),
            5 => Some(Self::Threaded),
            6 => Some(Self::Pinned),
            7 => Some(Self::Unpinned),
            8 => Some(Self::LinkCards),
            _ => None,
        }
    }

    /// A change to an earlier message (not a new one): resync sends that
    /// message as it is now.
    #[must_use]
    pub const fn updates(self) -> bool {
        !matches!(self, Self::Created)
    }
}

/// How long the log reaches back, in days (ADR 035): older gaps reload.
pub const KEEP_DAYS: i32 = 7;
/// How many days of partitions are made ahead.
pub const AHEAD_DAYS: i32 = 7;

/// What one [`maintain`] run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maintained {
    /// Daily partitions made.
    pub made: i32,
    /// Daily partitions dropped (older than `keep_days`).
    pub dropped: i32,
    /// Rows in the DEFAULT partition: should be none (partitions are made
    /// ahead); any means the task stopped for a week and needs a look.
    pub in_default: i64,
}

/// Makes the daily partitions for today and the next `ahead_days`, and
/// drops those older than `keep_days`. Idempotent; safe from two nodes at
/// once (the function takes no lock beyond the DDL's own).
///
/// # Errors
/// The database failed, or the days are out of range (1–31, 1–14).
pub async fn maintain(pool: &PgPool, keep_days: i32, ahead_days: i32) -> Result<Maintained, Error> {
    let row = sqlx::query!(
        r#"SELECT made AS "made!", dropped AS "dropped!", in_default AS "in_default!"
           FROM messaging.maintain_channel_events($1, $2)"#,
        keep_days,
        ahead_days
    )
    .fetch_one(pool)
    .await?;
    Ok(Maintained {
        made: row.made,
        dropped: row.dropped,
        in_default: row.in_default,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip_and_unknown_ones_are_none() {
        for k in [
            EventKind::Created,
            EventKind::Reacted,
            EventKind::Edited,
            EventKind::Deleted,
            EventKind::Threaded,
            EventKind::Pinned,
            EventKind::Unpinned,
            EventKind::LinkCards,
        ] {
            assert_eq!(EventKind::from_db(k.as_db()), Some(k));
        }
        assert_eq!(EventKind::from_db(0), None);
        assert_eq!(EventKind::from_db(99), None);
        assert!(!EventKind::Created.updates() && EventKind::Pinned.updates());
    }
}
