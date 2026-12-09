//! The portable client foundation (ADR 038): no GPUI, sockets, threads,
//! clock reads or keychain, so the same logic can serve every app.
//!
//! - [`backend`] (slice 1.11): the sans-IO `Backend` trait the app talks
//!   to the server through, its commands, events and types, and
//!   `MockBackend`, the simulated server (a test fixture, ADR 039).
//! - [`mock`] (slice 1.10): the mock people, workspaces and data.
//! - [`rules`] (slice 1.10): what forms and screens share, such as a
//!   countdown.
//! - [`sign_in`] (slice 3.1): sign-in's errors, the authorization link
//!   and its query codec; [`invite_preview`] (slice 4.2): invite codes;
//!   [`vault`]: where the session is kept.
//! - [`time`] (C6): [`time::Moment`], the host's monotonic clock in
//!   milliseconds, which the host reads and passes in (`now`).
//!
//! The I/O (the live connection, HTTP, the sign-in loopback, the keychain,
//! state files) is `kizuna-client-host-native`. Later the stores and the
//! engine join (docs/02-ARCHITECTURE.md §15.1).

pub mod backend;
pub mod invite_preview;
pub mod mock;
mod mock_backend;
pub mod rules;
pub mod sign_in;
pub mod time;
pub mod vault;
