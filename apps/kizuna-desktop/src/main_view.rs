//! What the window shows once the app is ready: the shell ([`crate::shell`]), and what it asks
//! of the window.

pub use crate::shell::Shell as MainView;

/// What the main view asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainEvent {
    SignOut,
    /// The server took no session for a change ("Sign in" on its failure): sign in again.
    SignIn,
}
