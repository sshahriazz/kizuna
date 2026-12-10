//! The client's side of the wire protocol (ADR 038, C12): plain functions
//! from core's [`Command`]s to the envelope's frames, and from the
//! server's replies, pushes and error frames back to core's types. No
//! socket, clock or thread: the host (`kizuna-client-host-native` on the
//! desktop) moves the bytes, and this crate builds for every host
//! (wasm32 included, `just portable`).
//!
//! [`connection`] is the connection itself as a sans-IO state machine
//! (C9): handshake, heartbeats, backoff, the outbox and sending again.
//! The host opens and closes sockets when it says, passes in the bytes
//! and the time, and hands its events to the app.
//!
//! [`wire`] holds one file per server context, as the contracts are split
//! under `contracts/`:
//!
//! - `wire/identity.rs`: sessions and profiles;
//! - `wire/directory.rs`: workspaces and invites;
//! - `wire/conversation.rs`: channels and categories;
//! - `wire/messaging/`: subscribing, sending, history and resync, edits,
//!   reactions and pins, saved and scheduled messages, drafts, held
//!   messages, a workspace's numbers, typing and search;
//! - `wire/readstate/`: marks and read positions, the inbox and alerts,
//!   notification preferences (C23);
//! - `wire/media.rs`: files, previews and pictures begun, download links,
//!   a channel's files, and the upload endpoint's answer (C24);
//! - `wire/access/`: roles, channel access, moderation, permissions and
//!   screening (C20);
//! - `wire/audit.rs` and `wire/compliance.rs`: the audit log's pages and
//!   entries, and data-subject requests (C25);
//! - `wire/gateway.rs`: the connection's own (`Hello`, `gateway.ping`, `Welcome`,
//!   `Control.SignedOut`'s reason);
//! - `wire/error.rs`: the server's error frame as core's `ApiError`;
//! - `wire/ids.rs`: typed ids in and out of the wire's bytes (C8).
//!
//! Each context file has, for its context only, the request (command →
//! type and payload), the reply (the server's `Any` → core's reply) and
//! the pushes (event type and payload → core's `Push`). `wire/mod.rs`
//! routes by context and names no context's command; its one exception
//! is the gateway's own ping (`Command::Ping` / `Reply::Pong`).
//!
//! # How to add a command
//!
//! Say identity gains `identity.fetch_blocks`:
//!
//! 1. **Core:** a variant in `IdentityCommand` and its answer in
//!    `IdentityReply` (`client/core/src/backend/command/identity.rs`).
//! 2. **The wire:** its arms in `request` and `reply` in
//!    `wire/identity.rs`, with a test in `wire/tests/identity.rs`: out as
//!    the gateway expects, back as the app keeps it, a wrong type or bad
//!    id not understood.
//! 3. **The mock:** its arm in `MockBackend`'s `serve_identity`
//!    (`client/core/src/mock_backend/serve.rs`), answering as the server
//!    does, and in `dispatch`'s rate-limit match there.
//! 4. **The engine:** who sends it (`client/engine/src/requests.rs`, the
//!    only place commands are named), the intent that asks for it, and
//!    where the reply goes (`client/engine/src/events.rs`). The app never
//!    sends a command itself; it hands the engine an intent.
//! 5. **The store,** if the command is a retried send
//!    (`client/store/src/message_store/outbox.rs`, `retry`).
//!
//! The routing in `wire/mod.rs` and the live backend match contexts, not
//! commands; the matches above are exhaustive, so the compiler points at
//! each one the new variant must join. A new *context* adds a file here,
//! an enum pair in core and one arm in each router.
//!
//! [`Command`]: kizuna_client_core::backend::Command

pub mod connection;
pub mod wire;
