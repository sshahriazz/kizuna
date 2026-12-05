//! Client foundation (no GPUI): talking to the Kizuna server.
//!
//! Slice 0.2 only knows the operational health endpoint; slice 1.9 adds
//! [`prefs`] (small state kept between runs, such as pane sizes); slice 1.10
//! adds [`rules`] (what forms and screens share, such as a countdown) and
//! the [`mock`] data every mock screen shows; slice 1.11 adds the [`backend`] seam (the `Backend`
//! trait and the simulated server, `MockBackend`); slice 2.2 adds the
//! [`gateway`] version handshake; slice 2.3 the [`live_backend`] (the real
//! connection) and `HybridBackend` (it, with the mock answering what the
//! server can't yet); slice 3.1 [`sign_in`] (the browser sign-in with
//! PKCE) and the [`vault`] (the session in the OS keychain). Later phases
//! add the sync engine and local store
//! (docs/02-ARCHITECTURE.md §15).

pub mod backend;
pub mod gateway;
pub mod health;
mod hybrid_backend;
pub mod invite_preview;
pub mod live_backend;
pub mod mock;
mod mock_backend;
pub mod prefs;
pub mod rules;
pub mod sign_in;
pub mod vault;
