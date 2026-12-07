//! A channel's settings (slice 5.3): rename it, set its topic, move it in
//! the sidebar, archive it. Each is in the caller's transaction; who may
//! is the app's to check.
//!
//! - **Moves** lock the workspace's live channels (in id order, so two
//!   moves never deadlock) and renumber the categories they touch from 0:
//!   moves in one workspace apply one at a time, and each says where every
//!   channel it shifted now is, so the apps converge on one order.
//! - **Archiving** takes the channel out of every list and frees its name;
//!   its messages, files and access stay.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Conversation, Error};

/// Where a channel now is, after a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub channel: Uuid,
    pub category: Option<Uuid>,
    pub position: i32,
}

/// `channels` (each a channel and its category, in order) with `moved`
/// put in `to` at `at` (past the end: last), renumbered from 0 in each
/// category touched; those whose place changed.
#[must_use]
pub fn arrange(
    channels: &[(Uuid, Option<Uuid>, i32)],
    moved: Uuid,
    to: Option<Uuid>,
    at: usize,
) -> Vec<Placed> {
    let Some(&(_, from, _)) = channels.iter().find(|c| c.0 == moved) else {
        return Vec::new();
    };
    let in_category = |category: Option<Uuid>| -> Vec<(Uuid, i32)> {
        channels
            .iter()
            .filter(|c| c.1 == category && c.0 != moved)
            .map(|c| (c.0, c.2))
            .collect()
    };
    let mut target = in_category(to);
    let old = channels.iter().find(|c| c.0 == moved).map_or(0, |c| c.2);
    target.insert(at.min(target.len()), (moved, old));
    let mut lists = vec![(to, target)];
    if from != to {
        lists.push((from, in_category(from)));
    }
    let mut placed = Vec::new();
    for (category, list) in lists {
        for (position, (channel, was)) in (0_i32..).zip(list) {
            let moved_category = channel == moved && from != to;
            if was != position || moved_category {
                placed.push(Placed {
                    channel,
                    category,
                    position,
                });
            }
        }
    }
    placed
}

impl Conversation {
    /// Renames channel `id` of `workspace` and sets its topic (`None`
    /// leaves each as it is; an empty topic clears it); whether anything
    /// changed.
    ///
    /// # Errors
    /// `NameTaken` when another live channel there has the name; the
    /// database failed.
    pub async fn update_in(
        conn: &mut PgConnection,
        id: Uuid,
        name: Option<&str>,
        topic: Option<&str>,
    ) -> Result<bool, Error> {
        let changed = sqlx::query!(
            "UPDATE conversation.channels
             SET name = coalesce($2, name),
                 topic = CASE WHEN $3::text IS NULL THEN topic ELSE nullif($3, '') END,
                 updated_at = now()
             WHERE id = $1 AND archived_at IS NULL
               AND (name, coalesce(topic, '')) IS DISTINCT FROM
                   (coalesce($2, name), coalesce($3, topic, ''))",
            id,
            name,
            topic
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(changed > 0)
    }

    /// Sets channel `id`'s slow mode (10.4) to `seconds` (checked by the
    /// caller); whether it changed.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_slowmode_in(
        conn: &mut PgConnection,
        id: Uuid,
        seconds: i32,
    ) -> Result<bool, Error> {
        let changed = sqlx::query!(
            "UPDATE conversation.channels SET slowmode_seconds = $2, updated_at = now()
             WHERE id = $1 AND archived_at IS NULL AND slowmode_seconds <> $2",
            id,
            seconds
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(changed > 0)
    }

    /// Moves channel `id` of `workspace` to `category` (`None`:
    /// uncategorised) at `position` (past the end: last); every channel
    /// whose place changed. One at a time per workspace.
    ///
    /// # Errors
    /// `NoSuchCategory` for a category of another workspace; the database
    /// failed.
    pub async fn move_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        id: Uuid,
        category: Option<Uuid>,
        position: u32,
    ) -> Result<Vec<Placed>, Error> {
        if let Some(category) = category {
            let ours = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM conversation.categories
                    WHERE id = $1 AND workspace_id = $2) AS "ours!""#,
                category,
                workspace
            )
            .fetch_one(&mut *conn)
            .await?;
            if !ours {
                return Err(Error::NoSuchCategory);
            }
        }
        // Locked in id order (no deadlocks); read in sidebar order.
        let mut rows = sqlx::query!(
            "SELECT id, category_id, position FROM conversation.channels
             WHERE workspace_id = $1 AND archived_at IS NULL
               AND kind IN ('text', 'announcement', 'forum') AND name IS NOT NULL
             ORDER BY id FOR UPDATE",
            workspace
        )
        .fetch_all(&mut *conn)
        .await?;
        rows.sort_by_key(|r| (r.position, r.id));
        let channels: Vec<_> = rows
            .iter()
            .map(|r| (r.id, r.category_id, r.position))
            .collect();
        let at = usize::try_from(position).unwrap_or(usize::MAX);
        let placed = arrange(&channels, id, category, at);
        if placed.is_empty() {
            return Ok(placed);
        }
        let ids: Vec<Uuid> = placed.iter().map(|p| p.channel).collect();
        let categories: Vec<Option<Uuid>> = placed.iter().map(|p| p.category).collect();
        let positions: Vec<i32> = placed.iter().map(|p| p.position).collect();
        sqlx::query!(
            "UPDATE conversation.channels c
             SET category_id = p.category_id, position = p.position, updated_at = now()
             FROM unnest($1::uuid[], $2::uuid[], $3::int[]) AS p(id, category_id, position)
             WHERE c.id = p.id",
            &ids,
            &categories as &[Option<Uuid>],
            &positions
        )
        .execute(&mut *conn)
        .await?;
        Ok(placed)
    }

    /// Archives channel `id`; whether it was live.
    ///
    /// # Errors
    /// The database failed.
    pub async fn archive_in(conn: &mut PgConnection, id: Uuid, by: Uuid) -> Result<bool, Error> {
        let changed = sqlx::query!(
            "UPDATE conversation.channels
             SET archived_at = now(), archived_by = $2, updated_at = now()
             WHERE id = $1 AND archived_at IS NULL AND workspace_id IS NOT NULL
               AND kind <> 'thread'",
            id,
            by
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(changed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_renumbers_the_categories_it_touches() {
        let (a, b, c, d) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let text = Some(Uuid::from_u128(9));
        let channels = [(a, None, 0), (b, None, 1), (c, text, 0), (d, text, 1)];
        // b to the top of its own list.
        assert_eq!(
            arrange(&channels, b, None, 0),
            [
                Placed {
                    channel: b,
                    category: None,
                    position: 0
                },
                Placed {
                    channel: a,
                    category: None,
                    position: 1
                },
            ]
        );
        // a into the category, last (past the end): b moves up.
        assert_eq!(
            arrange(&channels, a, text, 99),
            [
                Placed {
                    channel: a,
                    category: text,
                    position: 2
                },
                Placed {
                    channel: b,
                    category: None,
                    position: 0
                },
            ]
        );
        // Where it is already: nothing.
        assert!(arrange(&channels, d, text, 1).is_empty());
        // Unknown: nothing.
        assert!(arrange(&channels, Uuid::from_u128(7), None, 0).is_empty());
    }

    #[test]
    fn ties_and_gaps_are_renumbered() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        // Two made at once shared position 1; c sits after a gap. a keeps 1.
        let channels = [(a, None, 1), (b, None, 1), (c, None, 5)];
        assert_eq!(
            arrange(&channels, c, None, 0),
            [
                Placed {
                    channel: c,
                    category: None,
                    position: 0
                },
                Placed {
                    channel: b,
                    category: None,
                    position: 2
                },
            ]
        );
    }
}
