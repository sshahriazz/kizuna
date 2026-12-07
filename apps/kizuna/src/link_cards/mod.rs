//! Link cards (slice 11.3; docs/02 §9.43): owner decision 2026-12-07, the
//! server fetches outside pages for a message's links, through an
//! isolated fetcher with an SSRF guard ([`fetch`], [`guard`]), and reads
//! only their head ([`page`]). Cards come without images (the mock shows
//! none).
//!
//! [`LinkCards`] caches cards per link in memory ([`CACHE_TTL`], at most
//! [`CACHE_MAX`] links), a page that gave none too, so a link pasted in
//! many messages is fetched once in a while. Nothing fetched is kept at
//! rest in the clear: a message's cards are stored sealed with its key
//! (`crate::workspaces::link_cards`).

pub mod fetch;
pub mod guard;
pub mod page;

use std::time::Duration;

use kizuna_contract_messaging::link_cards::LinkCard;
use moka::sync::Cache;

pub use fetch::Fetcher;

/// How long a link's card (or that it has none) is kept.
pub const CACHE_TTL: Duration = Duration::from_secs(60 * 60);
/// The most links kept (a card is under a kilobyte).
pub const CACHE_MAX: u64 = 4_096;

/// The fetcher and its cache.
#[derive(Clone)]
pub struct LinkCards {
    fetcher: Fetcher,
    cache: Cache<String, Option<LinkCard>>,
}

impl std::fmt::Debug for LinkCards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkCards")
            .field("cached", &self.cache.entry_count())
            .finish_non_exhaustive()
    }
}

impl LinkCards {
    #[must_use]
    pub fn new(fetcher: Fetcher) -> Self {
        Self {
            fetcher,
            cache: Cache::builder()
                .max_capacity(CACHE_MAX)
                .time_to_live(CACHE_TTL)
                .build(),
        }
    }

    /// The link fetcher with its rules, or `None` (logged) if its client
    /// can't be built: then no message gets cards.
    #[must_use]
    pub fn from_default() -> Option<Self> {
        match Fetcher::new() {
            Ok(fetcher) => Some(Self::new(fetcher)),
            Err(e) => {
                tracing::error!(error = %e, "the link fetcher couldn't start: no link cards");
                None
            }
        }
    }

    /// `link`'s card, from the cache or fetched; `None` when it has none
    /// or can't be fetched (refused, failed: kept as none for a while).
    pub async fn card(&self, link: &str) -> Option<LinkCard> {
        if let Some(cached) = self.cache.get(link) {
            return cached;
        }
        let card = match self.fetcher.page(link).await {
            Ok(p) => page::card(link, &p.url, &p.html),
            Err(why) => {
                // Never the link: it is message content.
                tracing::debug!(?why, "a link got no card");
                None
            }
        };
        self.cache.insert(link.to_owned(), card.clone());
        card
    }
}
