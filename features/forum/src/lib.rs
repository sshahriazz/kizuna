//! Forum channels, live (work-list S16; docs/04 §9.8 "A forum post card", §9.7 "Forum tag" and
//! "Chips"; CLIENT-WORK V4.9, catalog 9.5), built from the forum view models
//! (`kizuna_client_view::forum`) and drawn from the kit.
//!
//! - [`ForumScreen`]: a forum channel's main pane, in place of a channel's messages. Its posts
//!   as cards (the sample's grid: pinned first, then by the sort), under a bar with the forum's
//!   tags as filter chips ("Filter by tag"), the sort ("Latest activity", "Newest", "Most
//!   replies", "Most votes") and New post. The cards are one roving list; Enter or a click
//!   opens a post's thread in the right panel ([`ForumEvent::Open`]: S9's thread panel, which
//!   the host shows, headed by the post's title; its first message's 👍 is the post's vote,
//!   S4's reactions). Nearing the end loads the next page. Loading shows the skeleton, a
//!   failed first page the screen error with Try again, an empty forum says how posts get
//!   there, and a filter that hides every post offers Show every post.
//! - [`NewPostPanel`]: starting a post in the right panel: its title, up to five of the
//!   forum's tags, and S5's composer on the forum (the host's), which sends the first message
//!   with them; the post shows in the grid as the server makes it. What was written stays when
//!   the panel closes, and a post still on its way, or refused, shows there again.
//! - [`ForumDialogs`]: Edit post, pinning, and Manage tags, for who may (a card's menu, the
//!   grid's bar, a post's thread).

mod bar;
mod card;
mod choose;
mod clock;
mod dialogs;
mod edit;
mod grid;
mod new_post;
mod screen;
mod tags;
mod waiting;

pub use clock::{Clock, set_clock};
pub use dialogs::ForumDialogs;
pub use edit::PostForm;
pub use new_post::{NewPostEvent, NewPostPanel, PostOf, PostViews};
pub use screen::{ForumEvent, ForumScreen};
pub use tags::TagsForm;

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// A forum's grid: its bar and its cards.
    pub const FORUM_VIEW: &str = "forum";
    /// One card of the grid (drawn near the screen only).
    pub const CARD_VIEW: &str = "forum-card";
    /// A card scrolled to before it was built.
    pub const BLANK_VIEW: &str = "forum-blank";
    /// Edit post's form.
    pub const EDIT_POST_VIEW: &str = "forum-edit-post";
    /// Manage tags' form.
    pub const TAGS_VIEW: &str = "forum-tags";
    /// A new post in the right panel: its header, title and tags (the composer counts as
    /// itself).
    pub const NEW_POST_VIEW: &str = "new-post";
}
