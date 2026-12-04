//! Client foundation (no GPUI): talking to the Kizuna server.
//!
//! Slice 0.2 only knows the operational health endpoint; slice 1.9 adds
//! [`prefs`] (small state kept between runs, such as pane sizes); slice 1.10
//! adds [`rules`] (what forms and screens share, such as a countdown) and
//! the [`mock`] data every mock screen shows; slice 1.11 adds the [`backend`] seam (the `Backend`
//! trait and the simulated server, `MockBackend`). Later phases add the
//! live backend, sync engine and local store (docs/02-ARCHITECTURE.md §15).

pub mod backend;
pub mod gateway;
pub mod health;
pub mod mock;
mod mock_backend;
pub mod prefs;
pub mod rules;
