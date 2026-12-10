//! The desktop client's I/O (ADR 038): everything `kizuna-client-core`
//! leaves to the host, for native builds (macOS, Windows, Linux).
//!
//! - [`live_backend`]: the real connection (slice 2.3), on its own Tokio
//!   thread, behind core's `Backend` trait: the app always talks to the
//!   server (C18 deleted the hybrid that put the mock behind it; the mock
//!   is a test fixture). What goes in the frames (commands, replies,
//!   pushes, error frames) is `kizuna-client-protocol`'s (C12); this
//!   crate moves the bytes.
//! - [`clock`] (C6): this computer's monotonic clock as core's `Moment`,
//!   the time the portable crates take (the conversion is here, at the
//!   edge).
//! - [`gateway`] (the version handshake, slice 2.2) and [`health`] (the
//!   operational endpoint, slice 0.2).
//! - [`sign_in`] (slice 3.1): the browser sign-in's HTTP calls, loopback
//!   port and PKCE; [`invite_preview`] (slice 4.2): an invite before
//!   signing in.
//! - [`keychain`]: core's `Vault` in the OS keychain (slice 3.1).
//! - [`local_db`] (C5.3): the engine's `LocalStore` as SQLite with
//!   SQLCipher, one encrypted file per account, its key in the keychain.
//! - [`media`] (C24, slice 11.1): files streamed up to the upload endpoint
//!   and down from a download link; [`compliance`] (C25, slice 14.1): a
//!   data export streamed down into a file.
//! - [`prefs`] (slice 1.9): small state kept in files between runs.
//! - [`network`] (C5.2): which network this computer reaches the internet
//!   through, looked at so the app can tell the connection it changed
//!   (sleep and wake come from GPUI: `kizuna-session`'s `follow_os`).
//!
//! The portable logic (types, rules, the mock, the sign-in link) is in
//! `kizuna-client-core`, which reads no clock and opens no socket.

pub mod clock;
pub mod compliance;
pub mod gateway;
pub mod health;
pub mod invite_preview;
pub mod keychain;
pub mod live_backend;
pub mod local_db;
pub mod media;
pub mod network;
pub mod prefs;
pub mod sign_in;

pub use live_backend::LiveBackend;
