//! Motion (docs/04 §7, §8.6): every animation in the app goes through here, read from the
//! theme's motion tokens (`cx.theme().motion`), never a raw time, curve or spring.
//!
//! - **Caller-owned state** (§7.1 rule 9): [`Transition`], [`Spring`], [`Presence`], [`Tint`]
//!   and [`MomentPlayer`] are small shared handles a view or a list row keeps with its data, so
//!   a row that scrolls out and back doesn't replay, and nothing animates on first appearance
//!   unless it is entering. Sample them while rendering; each asks for the next frame only
//!   while it moves (a timer, [`Wake`], while it waits or holds, or between capped frames) and
//!   always ends. No view asks for frames by hand.
//! - **Springs retarget** (§7.1 rule 6): position and velocity carry across a new target, so a
//!   toggle pressed twice turns back smoothly. A timed transition that is interrupted jumps to
//!   its end and the next starts from there.
//! - **[`Presence`]** keeps an overlay mounted until its exit ends (GPUI has no exit API):
//!   entering, present, exiting, absent; a leaving element takes no clicks or focus.
//! - **Movement apart from fades** ([`Mover`], §7.2.4): what moves, how far and how, and what
//!   each becomes under reduce motion. Everything else only fades or changes colour.
//! - **Reduce motion** (§7.2.5): springs snap; entrances and exits take the reduced fade
//!   (`duration-reduced`, linear, opacity only, at the end position) or end at once, per their
//!   choreography row; loops hold still; icon moments tint instead ([`icon`]).
//! - **Zeroed motion** (tests, K1): every time is zero, so every animation draws its end state at
//!   once; a zero loop period is a still loop, never a division.
//! - **Loops** ([`loops`]) run as SVG timed transformations (no re-render at all) or, for the
//!   typing dots, `with_animation` capped by `with_max_fps` in the caller's small leaf view.
//! - **Cost classes** ([`Cost`], §7.3/§7.4): each animation names its class; the window's
//!   ledger lets at most the budget's number of each run at once, and one more starts at its
//!   end state. Bookings are by owner, so an animation interrupted or toggled back keeps its
//!   one slot; a pane's content rides on its surface's booking ([`Cost::Rides`]).
//! - **The catalogue** ([`choreography`], §7.3) and **icon moments** ([`icon`],
//!   [`MomentPlayer`], §8.6) are kit functions, so components and screens never pick a
//!   duration.

pub mod budget;
pub mod choreography;
pub mod icon;
pub mod loops;
mod moment;
mod movement;
mod policy;
mod tint;
mod wake;
mod wall_wake;

pub use budget::{Cost, Owner};
pub use moment::{MomentFrame, MomentPlayer};
pub use movement::{Driver, How, Mover, Reach, Toward, Travel, UnderReduce};
pub use policy::{SpringToken, Unit, change, enter, exit, reduced_fade, spring};
pub use tint::{Tint, TintKind};
pub use wake::Wake;
pub use wall_wake::WallWake;

pub use crate::vendored::motion::{
    Curve, Phase, Presence, PresencePolicy, PresenceSample, Reduced, Sample, Spring, SpringPolicy,
    SpringSample, Status, Timing, Transition, TransitionPolicy,
};
