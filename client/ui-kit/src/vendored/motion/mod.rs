// Adapted from gpui-base 0.13.0 (`src/motion.rs` and `src/motion/`), Copyright 2024 - 2026
// Longbridge, Apache-2.0 (see `../LICENSE-APACHE` and `../NOTICE`). Changed for Kizuna: only
// caller-owned state is kept (no element-keyed `transition`, `spring` or `Presence`), times come
// in from the caller so the core is testable without a window, and reduce motion follows
// docs/04 §7.2.5 (the reduced fade with `duration-reduced`). Keyframes, sequences, staggers,
// reveal and the CSS easing keywords were not copied.

//! The motion core the kit's [`crate::motion`] builds on: easing curves, caller-owned timed
//! transitions, springs and presence.

mod curve;
mod presence;
mod spring;
mod timing;
mod transition;

pub use curve::Curve;
pub use presence::{Phase, Presence, PresencePolicy, PresenceSample};
pub use spring::{Spring, SpringPolicy, SpringSample};
pub use timing::{Reduced, Status, Timing};
pub use transition::{Sample, Transition, TransitionPolicy};
