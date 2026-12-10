//! Code copied from other projects and adapted (docs/CLIENT-WORK.md, design rule 5; ADR 024
//! as amended by A3: copy, no dependency). Every file here names its source crate and version
//! and says what changed; `LICENSE-APACHE` and `NOTICE` beside this module carry the licence
//! and attribution. Nothing outside the kit reaches this module directly: the kit re-exports
//! what it offers ([`crate::motion`], [`crate::calendar`]).

pub mod calendar;
pub mod motion;
pub mod time_segments;
