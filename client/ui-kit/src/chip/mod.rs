//! Chips (docs/04 §9.7 "Chips") and reaction chips (§9.6, §8.8.5).
//!
//! - **Filter chip** ([`filter_chip`]): a toggle button `size-chip` tall, `corner-pill`,
//!   `space-3` at the sides, a `line-edge` edge, `small` text, its icon `space-1-5` before the
//!   text. Off: `text-secondary` on `bg-control`, edge `border-edge`. On: `accent-text` on
//!   `accent-subtle`, edge `accent-border`, and `check` at `size-icon-xs` first, so the state
//!   is a shape as well as a colour; on a chip with an icon the check takes the icon's place
//!   (one leading glyph, in the icon's box, so the chip keeps its width); one without an icon
//!   can keep it too ([`Chip::keeps_width`]). Used by the search overlay's filters, forum tag
//!   filters (the tag's emoji first in its text), the inbox's filters, the new-DM picker and
//!   the do not disturb schedule's days.
//! - **Picker chip** ([`picker_chip`]): a filter whose value is picked from what it opens (the
//!   search overlay's From, In and Date): drawn as a filter chip with `chevron` at
//!   `size-icon-xs` last, on once it has a value, which it says after its label ("From: Mei
//!   Chen"); heard as a button with a popup, not a toggle.
//! - **Removable chip** ([`removable_chip`]): a chosen person or role, `text-primary` on
//!   `bg-control`, their face at `size-avatar-20` first and `x` at `size-icon-xs` last. The
//!   whole chip is the button that removes it ("Remove Mei Chen"); Backspace in the field
//!   before it removes the last one (the field's, S-tasks).
//! - **Reaction chip** ([`reaction_chip`]) and the **add chip** ([`add_reaction_chip`]):
//!   `size-reaction` tall, `corner-pill`, `space-2` at the sides, a `line-edge` edge, the
//!   `shadow-sticker` sticker; the emoji in a fixed `size-emoji-reaction` box, the count
//!   (`caption`, reaction weight) `space-1` after it. Others': `text-secondary` on `bg-raised`,
//!   edge `border-edge`; yours: `accent-text` on `accent-subtle`, edge `accent-edge`. A
//!   reaction chip is a toggle button, pressed when the reaction is yours.
//!
//! **States** (§10.3; contrast decides, K18, 2026-12-10). A chip under the pointer takes the
//! soft button's rule: `bg-pressed` in place of its `bg-control`, and `bg-hover` over that
//! pressed; a chip that is on lays `bg-pressed` over its accent, hovered and pressed alike (a
//! second layer drops its text under 7:1 in high-contrast dark). Its edge turns `border-strong`
//! and its content `text-primary`. A reaction chip's edge turns `border-strong` (yours:
//! `accent-solid`) and pressed lays `bg-pressed` and flattens the sticker; yours turns its
//! content `text-primary` under the pointer, as every toggle that is on does. The keyboard's
//! ring is drawn inside; disabled greys the content and the edge.
//!
//! **Motion** (K20): given the caller's [`ReactionMotion`](crate::emoji::ReactionMotion)
//! ([`ReactionChip::motion`]) a reaction chip fades in and out, turns its colour, cross-fades
//! its count, and its emoji pops, bursts and plays (§7.3 rows 51–56 and 61; the moving parts
//! are `reaction_face.rs`). The emoji is drawn from the kit's art ([`crate::emoji`]); one the
//! build doesn't know is its text. The add chip opens the emoji picker and is heard expanded
//! while it is open ([`ReactionChip::expanded`]). The tooltip naming who reacted is K16's;
//! give its sentence as the chip's description ([`ReactionChip::description`]). The reactions
//! bar (a toolbar with roving focus) is the message list's.

mod filter;
mod preview;
mod reaction;
mod reaction_face;
mod style;

use gpui::{App, Window};

pub use filter::{Chip, filter_chip, picker_chip, removable_chip};
pub use reaction::{
    ReactionChip, TipWanted, add_reaction_chip, reaction_chip, reaction_count, spoken_count,
};

use crate::traits::ToggleState;

/// What pressing a toggling chip makes its value: called with the next value.
pub type OnToggle = Box<dyn Fn(ToggleState, &mut Window, &mut App)>;
