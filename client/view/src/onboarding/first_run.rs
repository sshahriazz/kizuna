//! First run: create a workspace or join one (catalog slices 4.1 and 4.2; docs/04 §9.11
//! "First run: create or join": an onboarding page with choice cards, `plus`, `user-plus` and
//! `compass`). Shown once a signed-in person has no workspace: a new account after its
//! username, or someone whose list came back empty as the app opened.
//!
//! - **Create a workspace:** S12's create form (a name, Team or Community).
//! - **Join with an invite:** the join screen, with its preview ([`super::invite`]).
//! - **Discover communities:** live since slice 4.8 (G73): choosing it offers Browse
//!   communities, which opens Discover (S18's page).
//! - **Not now** (G133): the first run is never a dead end. Out of it, the main view shows
//!   Get started in its pane, with the rail, Direct messages and Settings around it.
//!
//! Everyone may create workspaces (owner decision 2026-12-05); a server set to admins only
//! says so in the create form, and joining still works.

use kizuna_client_store::Workspaces;

/// The headline (v1's).
pub const TITLE: &str = "Get started";
/// The sentence under it (v1's, with communities named: owner decision, the two kinds).
pub const INTRO: &str = "Make a workspace for your team or community, or join one.";
/// The choice cards' group, for screen readers. Not in docs/04 yet.
pub const CHOICES: &str = "How to start";
/// Under the Discover card, and its button (not in docs/04 yet).
pub const DISCOVER_ABOUT: &str = "Public communities on this server, by topic and language.";
/// Opens Discover.
pub const BROWSE: &str = "Browse communities";
/// Out of the onboarding page, into the main view (G133).
pub const NOT_NOW: &str = "Not now";
/// The main pane's place that shows the first run (G80).
pub const PLACE: &str = "Get started";

/// A way to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    Create,
    Join,
    /// Public communities (4.8, S18's Discover).
    Discover,
}

impl Choice {
    /// The cards, in order.
    pub const ALL: [Self; 3] = [Self::Create, Self::Join, Self::Discover];

    /// The card's title (the inventory's and S12's words).
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Create => "Create a workspace",
            Self::Join => "Join with an invite",
            Self::Discover => "Discover communities",
        }
    }

    /// The line under it. Not in docs/04 yet.
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Create => "Start one for your team or community.",
            Self::Join => "Use a link or code someone sent you.",
            Self::Discover => "Find public communities on this server.",
        }
    }

    /// Whether it can be chosen yet (every card can, since Discover went live: G73).
    #[must_use]
    pub const fn ready(self) -> bool {
        true
    }

    /// The card at `index` (out of range: the first).
    #[must_use]
    pub fn at(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    /// This card's place.
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }
}

/// Whether the first run is for a signed-in person (from their workspaces, topic
/// `Topic::Workspaces`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Their list isn't in yet.
    Unknown,
    /// They have none: the first run.
    FirstRun,
    /// They have some: the main view.
    Workspaces,
}

impl Need {
    /// What the person's workspaces say now.
    #[must_use]
    pub fn of(store: &Workspaces) -> Self {
        if !store.list().is_empty() {
            Self::Workspaces
        } else if store.loaded() && !store.fetching() {
            Self::FirstRun
        } else {
            Self::Unknown
        }
    }
}
