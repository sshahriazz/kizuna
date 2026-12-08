//! Finding people by name among a given set (slice 7.4: the `@` picker;
//! 4.3: the member list, ordered by group and presence first; later the DM
//! picker and access pickers). Who is in the set
//! (a workspace's members) is the caller's to say; identity matches their
//! names.
//!
//! Matching (12.1's quick switcher, as its channels rank in
//! `contracts/conversation` `search::rank`): the display name or confirmed
//! @username starts with the query, then a word of the name does; and for
//! three letters or more (spaces aside), then either has it anywhere,
//! then has its letters in order ("jnsmth" finds Jane Smith). Shorter
//! queries match by starts only, so one or two letters don't list half a
//! workspace. Within each group the better matches come first.
//!
//! One statement on the primary key for the set (`= ANY`), filtered by
//! name, sorted and paged, with the total: the set bounds it, so no
//! trigram index is needed. That is fine while a workspace is thousands
//! of people; at the design point (100k), typeahead moves to the
//! `kizuna-people-v1` search index (docs/03 §9).

use kizuna_contract_identity::profiles::Profile;
use uuid::Uuid;

use super::{Store, db};
use crate::Error;

/// A page of people found, and how many match in all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// By group, how well they match, presence, display name ignoring
    /// case, then id (without [`Ranks`]: by match, display name, then id).
    pub profiles: Vec<Profile>,
    pub total: u32,
    /// Each profile's group, in the order of `profiles`.
    pub group_of: Vec<i32>,
    /// The groups with a match, in order, and how many match in each.
    pub groups: Vec<(i32, u32)>,
}

/// How to order people before their names (4.3, the member list): a group
/// and a presence for each of the ids, lower first.
#[derive(Debug, Clone, Copy)]
pub struct Ranks<'a> {
    pub group: &'a [i32],
    pub presence: &'a [i16],
}

/// The fewest letters (spaces aside) a query needs to match anywhere or by
/// its letters in order: the quick switcher's (`contracts/conversation`
/// `search::FUZZY_FROM`).
const FUZZY_FROM: usize = 3;

/// `c` for a `LIKE` pattern: `\`, `%` and `_` escaped (`\` is Postgres's
/// default `LIKE` escape).
fn push_literal(out: &mut String, c: char) {
    if matches!(c, '\\' | '%' | '_') {
        out.push('\\');
    }
    out.push(c);
}

/// `query` as a `LIKE` prefix: trimmed, lowercased, escaped.
pub(super) fn like_prefix(query: &str) -> String {
    let mut out = String::with_capacity(query.len() + 1);
    for c in query.trim().to_lowercase().chars() {
        push_literal(&mut out, c);
    }
    out.push('%');
    out
}

/// `query` anywhere (trimmed, lowercased, escaped) and its letters in
/// order (spaces aside), as `LIKE` patterns: only when it has
/// [`FUZZY_FROM`] letters or more.
fn like_inside(query: &str) -> Option<(String, String)> {
    let query = query.trim().to_lowercase();
    let letters: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    if letters.len() < FUZZY_FROM {
        return None;
    }
    let mut anywhere = String::from("%");
    for c in query.chars() {
        push_literal(&mut anywhere, c);
    }
    anywhere.push('%');
    let mut in_order = String::from("%");
    for c in letters {
        push_literal(&mut in_order, c);
        in_order.push('%');
    }
    Some((anywhere, in_order))
}

impl Store {
    /// Of `ids` (existing, not erased), those whose display name, a word
    /// of it, or confirmed username starts with `query` (ignoring case;
    /// empty: all), sorted by display name then id: `limit` of them from
    /// `offset`, and how many match in all.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn find_among(
        &self,
        ids: &[Uuid],
        query: &str,
        offset: u32,
        limit: u32,
    ) -> Result<Found, Error> {
        self.find_ranked(ids, None, query, offset, limit).await
    }

    /// As [`Store::find_among`], ordered first by `ranks` (one of each per
    /// id; `None`: all alike), with how many match in each group. `ids`
    /// are distinct.
    ///
    /// # Errors
    /// `Invalid` when `ranks` doesn't match `ids`; `Unavailable` when the
    /// database fails.
    pub async fn find_ranked(
        &self,
        ids: &[Uuid],
        ranks: Option<Ranks<'_>>,
        query: &str,
        offset: u32,
        limit: u32,
    ) -> Result<Found, Error> {
        if ids.is_empty() || limit == 0 {
            return Ok(Found::default());
        }
        let alike: (Vec<i32>, Vec<i16>);
        let ranks = if let Some(r) = ranks {
            if r.group.len() != ids.len() || r.presence.len() != ids.len() {
                return Err(Error::Invalid("ranks must match the ids".into()));
            }
            r
        } else {
            alike = (vec![0; ids.len()], vec![0; ids.len()]);
            Ranks {
                group: &alike.0,
                presence: &alike.1,
            }
        };
        let prefix = like_prefix(query);
        let (anywhere, in_order) = like_inside(query).unzip();
        let rows = sqlx::query!(
            r#"WITH k AS (
                 SELECT p.id, p.username_confirmed_at IS NOT NULL AS confirmed,
                        CASE WHEN p.username_confirmed_at IS NOT NULL THEN p.username END AS handle,
                        p.username, f.display_name, lower(f.display_name) AS name, k.grp, k.pres
                 FROM unnest($1::uuid[], $5::int4[], $6::int2[]) AS k(id, grp, pres)
                 JOIN identity.principals p ON p.id = k.id
                 JOIN identity.profiles f ON f.principal_id = p.id
                 WHERE p.status <> 'erased'
               ),
               m AS (
                 SELECT * FROM (
                   SELECT k.*,
                          CASE WHEN $2 = '%' OR k.name LIKE $2 OR k.handle LIKE $2 THEN 0
                               WHEN k.name LIKE '% ' || $2 THEN 1
                               WHEN k.name LIKE $7 OR k.handle LIKE $7 THEN 2
                               WHEN k.name LIKE $8 OR k.handle LIKE $8 THEN 3
                          END AS tier
                   FROM k
                 ) ranked
                 WHERE tier IS NOT NULL
               ),
               g AS (SELECT grp, count(*) AS n FROM m GROUP BY grp)
               SELECT (SELECT coalesce(array_agg(grp ORDER BY grp), '{}') FROM g) AS "grps!: Vec<i32>",
                      (SELECT coalesce(array_agg(n ORDER BY grp), '{}') FROM g) AS "counts!: Vec<i64>",
                      page.id AS "id?", page.username AS "username?",
                      page.confirmed AS "confirmed?", page.display_name AS "display_name?",
                      page.grp AS "grp?"
               FROM (SELECT 1) one
               LEFT JOIN LATERAL (
                 SELECT * FROM m ORDER BY m.grp, m.tier, m.pres, m.name, m.id
                 OFFSET $3 LIMIT $4
               ) page ON true"#,
            ids,
            prefix,
            i64::from(offset),
            i64::from(limit),
            ranks.group,
            ranks.presence,
            anywhere,
            in_order,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
        let groups: Vec<(i32, u32)> = rows.first().map_or_else(Vec::new, |r| {
            r.grps
                .iter()
                .zip(&r.counts)
                .map(|(g, n)| (*g, count(*n)))
                .collect()
        });
        let total = groups
            .iter()
            .fold(0u32, |sum, (_, n)| sum.saturating_add(*n));
        let mut group_of = Vec::with_capacity(rows.len());
        let profiles = rows
            .into_iter()
            .filter_map(|r| {
                let profile = Profile {
                    principal_id: r.id?.as_bytes().to_vec(),
                    username: if r.confirmed? {
                        r.username?
                    } else {
                        String::new()
                    },
                    display_name: r.display_name?,
                    ..Profile::default()
                };
                group_of.push(r.grp?);
                Some(profile)
            })
            .collect();
        Ok(Found {
            profiles,
            total,
            group_of,
            groups,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{like_inside, like_prefix};

    #[test]
    fn a_query_is_a_literal_prefix() {
        assert_eq!(like_prefix("  Mei "), "mei%");
        assert_eq!(like_prefix(""), "%");
        assert_eq!(like_prefix("50%_off\\"), "50\\%\\_off\\\\%");
        assert_eq!(like_prefix("ÉMILE"), "émile%");
    }

    #[test]
    fn a_query_matches_inside_and_by_its_letters_in_order() {
        assert_eq!(
            like_inside(" Smi "),
            Some(("%smi%".into(), "%s%m%i%".into()))
        );
        assert_eq!(like_inside("j s"), None, "two letters");
        assert_eq!(
            like_inside("a_b%"),
            Some(("%a\\_b\\%%".into(), "%a%\\_%b%\\%%".into()))
        );
    }
}
