//! Onboarding after the browser sign-in (S19, CLIENT-WORK V4.12; catalog slices 3.1, 3.2 and
//! 4.2): the steps between signing in and the shell. The server picker and the sign-in itself
//! are V2.1's (the app's `onboarding`).
//!
//! - [`username`]: Choose your username, once, after a new account's first sign-in; then fixed.
//! - [`invite`]: Join by invite: a link or code, the workspace's preview, Accept invite; signed
//!   out, an account first, then the join.
//! - [`first_run`]: Get started: create a workspace, join one, or discover a community.
//! - [`link`]: an invite link opened from outside the app (D10, G78).
//! - [`rules`]: the newcomer's rules step, where the composer would be (G26).
//!
//! The answers these wait for are HTTP calls no store keeps (the username, the invite's
//! preview) or one command's reply (the join), so they are the screens' own state machines,
//! driven by the host as S12's forms are.

pub mod first_run;
pub mod invite;
pub mod link;
pub mod rules;
pub mod username;

pub use first_run::{Choice, Need};
pub use invite::{Accept, InviteCard, JoinInvite, JoinPhase};
pub use link::LinkOpened;
pub use username::{Answer, UsernameForm};
