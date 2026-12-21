//! View models (ADR 038; plan V1.C2, work-list C30): what a screen shows,
//! as plain data, built from the [`Engine`]'s state per [`Topic`].
//!
//! The host's view (a GPUI entity today, a Flutter widget later) holds a
//! [`Memo`] of its model, refreshes it when the engine reports changed
//! topics, and redraws only when [`Memo::refresh`] says
//! [`Refresh::Changed`]. The view maps the model onto the kit; it formats
//! nothing and decides nothing.
//!
//! ```text
//! // When the view is made:
//! let mut memo = Memo::<ChannelListModel>::new(&engine, args);
//! // After each engine.poll(now) that reported topics, and whenever the
//! // arguments change (scrolling moves the window):
//! if memo.refresh(&engine, &args).redraw() { cx.notify(); }
//! // In render: map memo.model() onto the kit.
//! ```
//!
//! # The rules
//!
//! Every view model in this crate follows them; S3 (the channel's
//! messages) and every screen after it build on them.
//!
//! 1. **Plain data.** A view model owns its values: strings, numbers,
//!    flags, ids and this crate's roles ([`Tone`], [`Glyph`]). No
//!    references into the engine or the stores, no closures, no `Rc` or
//!    `RefCell`, no GPUI types (`SharedString`, `Hsla`, `Pixels`, …). It is
//!    `Send + 'static`, and derives `Debug`, `Clone` and `PartialEq`
//!    ([`ViewModel`] asks for them), so a host can build it anywhere,
//!    compare it, and hand it to another thread (Flutter's, later).
//! 2. **A visible window, never a whole store.** A list's model carries
//!    [`Rows`]: the rows of the [`Window`] the view shows (at most
//!    [`Window::MAX_ROWS`]) and the list's total, which the view needs to
//!    scroll (`uniform_list`'s item count). Rows outside the window are
//!    never built: the list is walked as cheap borrowed sources and a row
//!    is made only for each source in the window ([`Rows::collect`]).
//!    Other models carry only what is on screen.
//! 3. **Built per topic.** [`ViewModel::topics`] names every topic whose
//!    state [`ViewModel::build`] reads, and `build` reads the engine only
//!    through the reads those topics document (each [`Topic`] variant
//!    names its reads). Reading a topic not named is a bug: the model
//!    would go stale when it changes.
//! 4. **Rebuilt only when a revision moves.** A [`Memo`] keeps the model
//!    with the [`Stamp`] it was built at (each named topic's
//!    [`Revision`]) and its arguments. [`Memo::refresh`] rebuilds only
//!    when one of those revisions moved or the arguments changed (another
//!    workspace, another window), and says [`Refresh::Changed`] only when
//!    the new model differs: a change outside the window redraws nothing.
//! 5. **Display-ready.** What the view shows is worked out here: labels,
//!    counts in words, the accessibility label (what a screen reader says
//!    for the element, its state flags apart), grouping flags (first in a
//!    group, indented), states (selected, read-only, loading). Each model's
//!    words are constants in its module, one place each.
//! 6. **Roles, not theme values.** Colours, sizes, fonts, icons and
//!    durations belong to the kit and the identity. A model says what
//!    something *is*: a [`Tone`] (the kit's tones, one to one) or a
//!    [`Glyph`] (what an icon stands for; the kit picks the icon). Never a
//!    colour, a size, an icon name or a duration.
//! 7. **Pure and cheap.** No clock reads (a time comes in the arguments as
//!    a `Moment`), no I/O, no randomness: the same state and arguments give
//!    the same model. `build` walks only the state it reads, allocates for
//!    the window only, and never sorts or clones a store (the stores keep
//!    their order).
//! 8. **Ids for intents.** A row carries the id the view hands back in an
//!    intent (`Intent::OpenChannel { channel: row.id }`); a view model
//!    never changes the engine.
//! 9. **Tested as plain Rust.** Each model is tested on an engine driven
//!    by a scripted backend, with no window: its window, that each named
//!    topic rebuilds it and an unnamed one doesn't, and its words.
//! 10. **Small files.** One module per screen area (`channel_list`, S3's
//!     `channel`), each file about 500 lines or less.
//!
//! **Portable** (ADR 038): no GPUI, sockets, threads, clock reads or
//! keychain (`cargo xtask check-boundaries`), and it builds for wasm32
//! (`just portable`).
//!
//! # What is here
//!
//! - [`ViewModel`], [`Stamp`], [`Memo`] and [`Refresh`] (`model`): the
//!   rebuild-by-revision rule.
//! - [`Window`] and [`Rows`] (`window`): the visible window of a list.
//! - [`Tone`] and [`Glyph`] (`role`): what things are, for the kit to map.
//! - [`ChannelListModel`] (`channel_list`): a workspace's channels in the
//!   sidebar, the example every list model follows.
//! - [`ChannelModel`] and [`ChannelView`] (`channel`): a channel's messages
//!   (S3): rows with their groups, day and "New messages" dividers, words
//!   and accessibility text, kept by the view and rebuilt in place, with
//!   the list's edits for K7; [`TypingModel`], who else is typing.
//! - [`composer`]: the composer (S5): [`ComposerModel`] (the frame around
//!   the editor: placeholder, read-only strip, reply and edit bars, the
//!   attachment tray, slow mode and offline), and the editor's text as
//!   sends, edits and drafts.
//! - [`body`]: a message's words as rows draw them, the render form (C31),
//!   built where the message was read and shared, never parsed here.
//! - [`inbox`]: the inbox (S10): [`InboxModel`], the filters and their
//!   rows; an OS notification's words, the level menus and the do not
//!   disturb schedule's words.
//! - [`people`]: the account strip and presence picker, a profile, the
//!   member list and the custom status editor's choices (S11).
//! - [`shell`]: the shell's regions (S2): [`RailModel`] (the workspace
//!   rail), [`ChannelHeaderModel`], [`StatusBarModel`] and [`BannerModel`]
//!   (the connection, the round trip, syncing and slow down).
//! - [`dms`]: DMs and groups (S8): [`DmListModel`] (the sidebar's section
//!   and the DM list), [`DmBadgeModel`] (the rail tile's count),
//!   [`DmHeaderModel`] and the new-DM [`Picker`].
//! - [`workspaces`]: create, join, the workspace menu, invites and leaving
//!   (S12).
//! - [`admin`]: workspace settings (roles, channel access, members,
//!   invites, moderation, rules screening, the audit log, the overview's
//!   numbers) and Discover (S18).
//! - [`forum`]: a forum's grid of posts, its tag filters and sort, and
//!   starting a post (S16).
//! - [`onboarding`]: the username step, join by invite with its preview,
//!   and the first run (S19).
//! - [`search`]: the quick switcher's results and the search overlay's
//!   state and results (S15).
//! - [`settings`]: Settings (S17): the pages, sessions and devices,
//!   security activity, privacy (export and deletion), accessibility, and
//!   appearance's and keybindings' choices.
//!
//! [`Engine`]: kizuna_client_engine::Engine
//! [`Topic`]: kizuna_client_engine::Topic
//! [`Revision`]: kizuna_client_engine::Revision

pub mod admin;
pub mod body;
pub mod channel;
pub mod channel_list;
pub mod channels;
pub mod composer;
pub mod dms;
pub mod forum;
pub mod inbox;
pub mod kept;
mod model;
pub mod onboarding;
pub mod people;
mod role;
pub mod search;
pub mod settings;
pub mod shell;
pub mod threads;
mod window;
pub mod workspaces;

#[cfg(test)]
mod tests;

pub use channel::{ChannelArgs, ChannelModel, ChannelView, TypingModel};
pub use channel_list::{ChannelListArgs, ChannelListModel};
pub use composer::{ComposerArgs, ComposerModel};
pub use dms::{DmBadgeModel, DmHeaderModel, DmListArgs, DmListModel, Picker};
pub use inbox::{InboxArgs, InboxModel};
pub use model::{Memo, Refresh, Stamp, ViewModel};
pub use role::{Glyph, Tone};
pub use shell::{BannerModel, ChannelHeaderModel, RailModel, StatusBarModel};
pub use window::{Rows, Window};
