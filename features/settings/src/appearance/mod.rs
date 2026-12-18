//! Appearance: the page ([`AppearancePage`]) and the preferences this device keeps and the
//! account syncs ([`sync`]). The one place in a feature allowed to name the identity
//! (`xtask/src/boundaries/v2.rs`, `IDENTITY_SCREENS`).

mod page;
pub mod sync;

pub(crate) use page::AppearancePage;
pub use sync::{Change, change, install, refused, retry, saved};
