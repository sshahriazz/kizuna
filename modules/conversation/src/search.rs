//! The quick switcher's channels (slice 12.1): the channels of some
//! workspaces that might match a query, for the app to rank
//! (`kizuna_contract_conversation::search::rank`) and check.

use kizuna_contract_conversation::ChannelKind;
use kizuna_contract_conversation::search::{fuzzy, letters};
use uuid::Uuid;

use super::{Channel, Conversation, Error};

/// `text` as plain characters in a `LIKE` pattern (`\` is Postgres's
/// default escape).
fn escaped(text: impl Iterator<Item = char>) -> String {
    let mut out = String::new();
    for c in text {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What a name must be `LIKE` to match `query` at all: have it, or (a
/// fuzzy query) have its letters in order, which having it implies.
fn name_pattern(query: &str) -> String {
    if fuzzy(query) {
        let mut out = String::from("%");
        for c in letters(query) {
            out.push_str(&escaped(std::iter::once(c)));
            out.push('%');
        }
        out
    } else {
        format!("%{}%", escaped(query.chars()))
    }
}

impl Conversation {
    /// The channels of `workspaces` (not archived, not threads) whose name
    /// or topic could match `query` (lower case, as the contract's
    /// `search::query` gives it): a superset of what `search::rank`
    /// accepts, names starting with it first, at most `cap`. One
    /// statement over the workspaces' rows of the sidebar's index.
    ///
    /// # Errors
    /// The database failed.
    pub async fn search_channels(
        &self,
        workspaces: &[Uuid],
        query: &str,
        cap: i64,
    ) -> Result<Vec<Channel>, Error> {
        if workspaces.is_empty() || query.is_empty() {
            return Ok(Vec::new());
        }
        let name = name_pattern(query);
        let topic = format!("%{}%", escaped(query.chars()));
        let prefix = format!("{}%", escaped(query.chars()));
        let rows = sqlx::query!(
            r#"SELECT ch.id, ch.workspace_id AS "workspace_id!", ch.kind, ch.category_id,
                      ch.name AS "name!", coalesce(ch.topic, '') AS "topic!", ch.position,
                      ch.created_by,
                      (extract(epoch FROM ch.created_at) * 1000)::bigint AS "created_ms!",
                      ch.slowmode_seconds
               FROM conversation.channels ch
               WHERE ch.workspace_id = ANY($1) AND ch.archived_at IS NULL
                 AND ch.kind IN ('text', 'announcement', 'forum') AND ch.name IS NOT NULL
                 AND (lower(ch.name) LIKE $2 OR lower(ch.topic) LIKE $3)
               ORDER BY lower(ch.name) LIKE $4 DESC, length(ch.name), ch.name, ch.id
               LIMIT $5"#,
            workspaces,
            name,
            topic,
            prefix,
            cap
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Channel {
                id: r.id,
                workspace_id: r.workspace_id,
                kind: ChannelKind::from_db(&r.kind),
                category_id: r.category_id,
                name: r.name,
                topic: r.topic,
                position: r.position,
                created_by: r.created_by,
                created_at_ms: r.created_ms,
                slowmode_seconds: r.slowmode_seconds,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::name_pattern;

    #[test]
    fn patterns_escape_and_spread_fuzzy_letters() {
        assert_eq!(name_pattern("de"), "%de%");
        assert_eq!(name_pattern("a_%"), "%a%\\_%\\%%");
        assert_eq!(name_pattern("dv ops"), "%d%v%o%p%s%");
    }
}
