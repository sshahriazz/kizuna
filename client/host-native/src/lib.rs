//! The desktop client's I/O (ADR 038): everything `kizuna-client-core`
//! leaves to the host, for native builds (macOS, Windows, Linux).
//!
//! - [`live_backend`]: the real connection (slice 2.3), on its own Tokio
//!   thread, behind core's `Backend` trait; [`HybridBackend`] puts the
//!   mock behind it for what the server can't answer yet. What goes in
//!   the frames (commands, replies, pushes, error frames) is
//!   `kizuna-client-protocol`'s (C12); this crate moves the bytes.
//! - [`clock`] (C6): this computer's monotonic clock as core's `Moment`,
//!   the time the portable crates take (the conversion is here, at the
//!   edge).
//! - [`gateway`] (the version handshake, slice 2.2) and [`health`] (the
//!   operational endpoint, slice 0.2).
//! - [`sign_in`] (slice 3.1): the browser sign-in's HTTP calls, loopback
//!   port and PKCE; [`invite_preview`] (slice 4.2): an invite before
//!   signing in.
//! - [`keychain`]: core's `Vault` in the OS keychain (slice 3.1).
//! - [`prefs`] (slice 1.9): small state kept in files between runs.
//!
//! The portable logic (types, rules, the mock, the sign-in link) is in
//! `kizuna-client-core`, which reads no clock and opens no socket.

pub mod clock;
pub mod gateway;
pub mod health;
mod hybrid_backend;
pub mod invite_preview;
pub mod keychain;
pub mod live_backend;
pub mod prefs;
pub mod sign_in;

pub use hybrid_backend::{HybridBackend, Side};
pub use live_backend::LiveBackend;
