//! Client foundation (no GPUI): talking to the Kizuna server.
//!
//! Slice 0.2 only knows the operational health endpoint; slice 1.9 adds
//! [`prefs`] (small state kept between runs, such as pane sizes); slice 1.10
//! adds the [`rules`] forms check as people type and the [`mock`] data every
//! mock screen shows. Later phases add the `Backend` trait, sync engine and
//! local store (docs/02-ARCHITECTURE.md §15).

pub mod health;
pub mod mock;
pub mod prefs;
pub mod rules;
