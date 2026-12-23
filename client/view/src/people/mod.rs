//! People (S11; docs/04 §9.5 Account strip and Right panel, §9.7 Presence, §9.9 Presence picker
//! and Profile popover): the account strip and its presence picker ([`AccountModel`]), a
//! person's profile as the popover and the full profile show it ([`ProfileModel`]), the member
//! list ([`MemberListModel`] over the [`MemberPages`] the host keeps), and the custom status
//! editor's choices and times ([`times`]); choosing people by name ([`Picker`]).

pub mod account;
pub mod members;
pub mod picker;
pub mod profile;
pub mod times;
pub mod words;

pub use account::{AccountArgs, AccountModel, Chosen, presence_word};
pub use members::{ListState, MemberItem, MemberListArgs, MemberListModel, MemberPages, MemberRow};
pub use picker::{Picked, Picker, PickerMode};
pub use profile::{Answer, ProfileArgs, ProfileModel, ProfileState};
pub use times::{ClearAfter, SUGGESTIONS, Suggestion};

#[cfg(test)]
mod picker_tests;
