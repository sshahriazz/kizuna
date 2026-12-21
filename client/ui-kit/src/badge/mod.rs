//! Labels and marks that say what something is (docs/04 §9.7): tags, status words, icon tiles
//! and monograms. Count badges and unread marks are K17's ([`crate::list_item`]): a tile or an
//! avatar wears K17's badge in its own ring ([`crate::avatar::RailTile::mentions`]).
//!
//! - **Tag** ([`tag`]): `size-badge` tall, `space-1-5` at the sides, `radius-xs`, `micro`.
//!   Neutral, `text-secondary` on `bg-control`; toned, a status's `-text` on its `-bg`. A
//!   neutral tag inside a row drops its fill while the row is hovered or pressed
//!   ([`Tag::in_row`]), and on a selected row or a hovered tinted message ([`Tag::bare`]), so
//!   its text is checked on the row's own surface. A forum tag's emoji comes first, `space-1`
//!   before its name, drawn as text. Tags never truncate. [`coming_soon`] is the neutral
//!   "Coming soon" tag that follows a control which isn't there yet (§9.8, *Coming soon*), at a
//!   choice card's top right with [`Tag::corner`].
//! - **Status** ([`status`]): a `size-dot` dot in a tone's `-solid`, then a word in `small`,
//!   `text-secondary`, `space-1-5` apart ("Active", "Paused", "Revoked").
//! - **Icon tile** ([`icon_tile`]) and **monogram** ([`monogram`]): an icon on a tone's
//!   rounded square, or someone's initials on their hue; `radius-sm` and `size-icon-md` under 40
//!   px, `radius-md` and `size-icon-lg` from 40.
//!
//! - **Role dot** ([`role_dot`]): a `size-dot` disc in a role's colour (`border-strong` when
//!   it has none) before its name: on member chips ([`Tag::role`]), hierarchy rows and the
//!   permission matrix's headers; ringed in `border-strong` when its colour wouldn't show on
//!   its surface (under 3:1), and always in high contrast.
//!
//! None of them moves, and none takes the pointer. A tag or a status is heard as a label with
//! its words unless the row around it already says them ([`Tag::decorative`]); an icon tile or a
//! monogram is decorative unless named ([`IconTile::label`]).

mod preview;
mod role_dot;
mod status;
mod tag;
mod tile;

pub use role_dot::{role_colour, role_dot, role_dot_edged};
pub use status::{StatusLabel, status};
pub use tag::{Tag, coming_soon, tag};
pub use tile::{IconTile, TileSize, icon_tile, monogram};
