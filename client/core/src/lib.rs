//! Client foundation (no GPUI): talking to the Kizuna server.
//!
//! Slice 0.2 only knows the operational health endpoint. Later phases add the
//! `Backend` trait, sync engine and local store (docs/02-ARCHITECTURE.md §15).

pub mod health;
