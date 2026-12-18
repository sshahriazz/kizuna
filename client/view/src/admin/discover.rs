//! Discover (slice 4.8; owner decisions 2026-12-08): public communities, found by words, a
//! fixed category and a language, a page at a time; a card opens a preview of what a
//! stranger sees (its channels, whether newcomers agree to rules first) with Join. Teams are
//! never listed.
//!
//! The server answers a page only to the asker (`directory.discover_workspaces`), so the host
//! keeps the pages in [`DiscoverPages`] and hands them in, with the preview open.
//!
//! - **Topics:** [`Topic::Workspaces`] (a community joined meanwhile shows "Joined").

use std::sync::Arc;

use kizuna_client_core::backend::directory::limits::DISCOVER_PAGE_DEFAULT;
use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, DiscoverListing, DiscoverQuery, Reply,
    WorkspaceCategory, WorkspaceId, WorkspacePreview,
};
use kizuna_client_engine::{Engine, Topic};

use super::words as w;
use super::{Answer, Loading};
use crate::ViewModel;

/// The listings found so far for one search.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscoverPages {
    /// What was typed (trimmed).
    pub query: String,
    pub category: WorkspaceCategory,
    /// A language tag; empty: any.
    pub language: String,
    listings: Vec<DiscoverListing>,
    total: u32,
    asking: Option<CommandId>,
    loaded: bool,
    failed: bool,
}

impl DiscoverPages {
    /// Nothing yet for this search.
    #[must_use]
    pub fn new(query: &str, category: WorkspaceCategory, language: &str) -> Self {
        Self {
            query: query.trim().to_owned(),
            category,
            language: language.to_owned(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn listings(&self) -> &[DiscoverListing] {
        &self.listings
    }

    #[must_use]
    pub fn total(&self) -> u32 {
        self.total
    }

    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    #[must_use]
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// More match than have come.
    #[must_use]
    pub fn has_more(&self) -> bool {
        !self.loaded || self.listings.len() < usize::try_from(self.total).unwrap_or(0)
    }

    /// The next page to ask for, unless one is on its way or none is left.
    #[must_use]
    pub fn next(&self) -> Option<DiscoverQuery> {
        if self.asking.is_some() || !self.has_more() {
            return None;
        }
        Some(DiscoverQuery {
            query: self.query.clone(),
            offset: u32::try_from(self.listings.len()).unwrap_or(u32::MAX),
            limit: DISCOVER_PAGE_DEFAULT,
            category: self.category,
            language: self.language.clone(),
        })
    }

    /// The next page went as `id`.
    pub fn asked(&mut self, id: CommandId) {
        self.asking = Some(id);
        self.failed = false;
    }

    /// The page was refused before it went (the words too long): failed.
    pub fn refused(&mut self) {
        self.asking = None;
        self.failed = true;
    }

    /// The server's answer to command `id`; true if the pages changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.asking != Some(id) {
            return false;
        }
        self.asking = None;
        match result {
            Ok(Reply::Directory(DirectoryReply::Discovered { listings, total })) => {
                for l in listings {
                    if !self.listings.iter().any(|h| h.id == l.id) {
                        self.listings.push(l.clone());
                    }
                }
                self.total = *total;
                self.loaded = true;
            }
            _ => self.failed = true,
        }
        true
    }
}

/// The pages, and the preview open with its answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscoverArgs {
    pub pages: Arc<DiscoverPages>,
    pub preview: Option<(WorkspaceId, Answer<WorkspacePreview>)>,
    /// A join on its way.
    pub joining: Option<WorkspaceId>,
}

/// A community's card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: WorkspaceId,
    pub name: String,
    pub description: String,
    pub icon_colour: Option<u32>,
    /// "1,284 members".
    pub members: String,
    /// "Gaming · English"; empty: neither given.
    pub tags: String,
    pub joined: bool,
    /// "Book Club, 1,284 members, Gaming · English, joined".
    pub a11y_label: String,
}

/// The preview open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub id: WorkspaceId,
    pub state: Loading,
    pub card: Option<Card>,
    pub channels: Vec<String>,
    /// "Newcomers agree to its rules before they post."; empty: no screening.
    pub screening: &'static str,
    pub joining: bool,
}

/// Discover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverModel {
    pub state: Loading,
    /// "24 communities".
    pub count: String,
    pub cards: Vec<Card>,
    pub more: bool,
    pub more_failed: bool,
    /// "All categories", then the fixed list.
    pub categories: Vec<(WorkspaceCategory, &'static str)>,
    pub category: usize,
    /// "Any language", then the offered ones.
    pub languages: Vec<(&'static str, &'static str)>,
    pub language: usize,
    pub preview: Option<Preview>,
}

/// A language tag's name ("en" → "English"); a tag not offered, as given.
#[must_use]
pub fn language_name(tag: &str) -> String {
    w::LANGUAGES
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(tag))
        .map_or_else(|| tag.to_owned(), |(_, name)| (*name).to_owned())
}

/// `l`'s card; `joined` also when the person's list has it now.
fn card(l: &DiscoverListing, joined: bool) -> Card {
    let members = w::members_count(l.member_count);
    let tags = [l.category.label().to_owned(), language_name(&l.language)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let a11y_label = [
        Some(l.name.clone()),
        Some(members.clone()),
        (!tags.is_empty()).then(|| tags.clone()),
        joined.then(|| w::JOINED.to_lowercase()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    Card {
        id: l.id,
        name: l.name.clone(),
        description: l.description.clone(),
        icon_colour: l.icon_colour,
        members,
        tags,
        joined,
        a11y_label,
    }
}

impl ViewModel for DiscoverModel {
    type Args = DiscoverArgs;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Workspaces]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pages = &args.pages;
        let mine = |id: WorkspaceId| engine.workspaces().get(id).is_some();
        let cards: Vec<Card> = pages
            .listings()
            .iter()
            .map(|l| card(l, l.joined || mine(l.id)))
            .collect();
        let state = match (pages.loaded(), pages.failed()) {
            (true, _) => Loading::Ready,
            (false, true) => Loading::Failed,
            (false, false) => Loading::Loading,
        };
        let mut categories = vec![(WorkspaceCategory::Unspecified, w::ALL_CATEGORIES)];
        categories.extend(WorkspaceCategory::ALL.iter().map(|c| (*c, c.label())));
        let category = categories
            .iter()
            .position(|(c, _)| *c == pages.category)
            .unwrap_or(0);
        let mut languages = vec![("", w::ANY_LANGUAGE)];
        languages.extend(w::LANGUAGES.iter().copied());
        let language = languages
            .iter()
            .position(|(t, _)| t.eq_ignore_ascii_case(&pages.language))
            .unwrap_or(0);
        let preview = args.preview.as_ref().map(|(id, answer)| {
            let (state, got) = match answer {
                Answer::Waiting => (Loading::Loading, None),
                Answer::Failed => (Loading::Failed, None),
                Answer::Got(p) => (Loading::Ready, Some(p)),
            };
            let listing = got
                .map(|p| &p.listing)
                .or_else(|| pages.listings().iter().find(|l| l.id == *id));
            Preview {
                id: *id,
                state,
                card: listing.map(|l| card(l, l.joined || mine(l.id))),
                channels: got.map_or_else(Vec::new, |p| {
                    p.channel_names.iter().map(|n| format!("#{n}")).collect()
                }),
                screening: if got.is_some_and(|p| p.rules_screening) {
                    w::SCREENING_NOTE
                } else {
                    ""
                },
                joining: args.joining == Some(*id),
            }
        });
        let total = pages.total();
        Self {
            state,
            count: if total == 1 {
                format!("1 {}", w::COMMUNITY_ONE)
            } else {
                format!("{} {}", w::number(total.into()), w::COMMUNITIES)
            },
            cards,
            more: pages.loaded() && pages.has_more() && !pages.failed(),
            more_failed: pages.loaded() && pages.failed(),
            categories,
            category,
            languages,
            language,
            preview,
        }
    }
}
