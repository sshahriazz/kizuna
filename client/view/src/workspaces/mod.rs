//! Workspaces (S12, CLIENT-WORK V4.5; catalog slices 4.1–4.7): create one,
//! join one with an invite, the workspace menu on the sidebar's head,
//! inviting people (a link to share, and personal invites), and leaving.
//!
//! - [`WorkspaceMenuModel`] (`menu`): the head's name and the menu's items,
//!   each enabled or disabled with why; the leave confirmation's words.
//! - [`NewWorkspaceModel`], [`CreateForm`] and [`JoinForm`] (`create`): the
//!   "Create a workspace" page: may this person create one, the create and
//!   the join.
//! - [`InviteLink`] (`invite_link`) and [`InvitePeople`]
//!   (`invite_people`): the invite dialog's link and people search. Invite
//!   links and search results are answers no store keeps, so these are the
//!   dialog's own state: the host asks each for an intent, sends it, and
//!   hands back what sending came to and the reply.
//! - [`Failure`] (`failure`): a failure's words, and whether Try again may
//!   help, as the engine's retry policy says.
//!
//! Switching is the rail's ([`crate::RailModel`]); after leaving, the shell
//! opens the first workspace left (the store drops the one left).

pub mod create;
pub mod failure;
pub mod invite_link;
pub mod invite_people;
pub mod menu;

pub use create::{CreateAccess, CreateForm, JoinForm, NewWorkspaceModel};
pub use failure::Failure;
pub use invite_link::{Ask, InviteLink, InviteLinkView};
pub use invite_people::{Answered, Found, InvitePeople};
pub use menu::{MenuAction, WorkspaceMenuArgs, WorkspaceMenuModel};
