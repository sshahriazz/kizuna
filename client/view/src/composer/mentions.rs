//! Who the composer's `@` picker offers (docs/04 §9.3 "Pickers in the
//! editor": the name, then the username), from the people known here
//! ([`Topic::People`]): the authors in the windows, the people looked up.
//! The workspace's members come with S11 (F-S5).
//!
//! [`Topic::People`]: kizuna_client_engine::Topic::People

use kizuna_client_core::backend::PersonId;
use kizuna_client_engine::Engine;

/// The most the picker lists.
pub const FOUND_MAX: usize = 8;

/// One person the picker offers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub id: PersonId,
    /// "Mei Chen" (the chip's words, without the "@").
    pub name: String,
    /// "@mei" (empty: none).
    pub username: String,
}

/// How well `query` (lowercase) matches: 0 a name starting with it, 1 a
/// word of the name or the username starting with it, 2 anywhere in
/// either; `None` no match.
fn rank(name: &str, username: &str, query: &str) -> Option<u8> {
    let name = name.to_lowercase();
    let username = username.to_lowercase();
    if name.starts_with(query) {
        Some(0)
    } else if username.starts_with(query) || name.split_whitespace().any(|w| w.starts_with(query)) {
        Some(1)
    } else if name.contains(query) || username.contains(query) {
        Some(2)
    } else {
        None
    }
}

/// The people matching `query` (what follows the `@`; empty: everyone
/// known), best first, then by name; at most [`FOUND_MAX`]. You aren't
/// offered.
#[must_use]
pub fn find(engine: &Engine, query: &str) -> Vec<Found> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(u8, Found)> = engine
        .people()
        .known()
        .filter_map(|p| {
            let name = p.name();
            let rank = rank(&name, &p.username, &query)?;
            let username = if p.username.is_empty() {
                String::new()
            } else {
                format!("@{}", p.username)
            };
            Some((
                rank,
                Found {
                    id: p.id,
                    name,
                    username,
                },
            ))
        })
        .collect();
    found.sort_by(|(ra, a), (rb, b)| {
        ra.cmp(rb)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    found.truncate(FOUND_MAX);
    found.into_iter().map(|(_, f)| f).collect()
}
