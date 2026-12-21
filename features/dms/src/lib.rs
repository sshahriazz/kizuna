//! DMs and group DMs, live (work-list S8; docs/04 §9.5, §9.11, CLIENT-WORK V4.1): the person's
//! DMs from the engine's list, drawn from the DM models (`kizuna_client_view::dms`) with the
//! kit's parts. A DM's messages are the channel screen's (`kizuna_feature_messaging`), opened
//! with no workspace.
//!
//! - [`DmListScreen`]: every DM and group, newest first, as line rows (faces, presence, the
//!   newest message, unread and mentions); a search over them; New message. The skeleton while
//!   the first page loads, the screen error with Try again if it failed, the empty state.
//! - [`sidebar_row`]: a DM as the sidebar's tree item (§9.5 "DM rows"), for the shell's
//!   sidebar, which keeps the rows in its one roving list.
//! - [`dm_header`]: the open DM's header: the person with their presence (or the group's
//!   faces), Call (coming soon), Add people, Rename and Leave (groups), then the host's
//!   Details.
//! - [`DmDialogs`]: the new message picker (also Add people: adding to a group, or making one
//!   from a DM), Rename group and Leave group, in one dialog slot. It says where to go next
//!   with [`DmsEvent`].
//!
//! **Keys** (docs/04 §11.2's core set): ⌘N [`NewMessage`], ⌘⇧K [`AllDirectMessages`], both in
//! the kit's registry ([`init`]); the host answers them, and the header's buttons' actions,
//! with [`on_actions`].
//!
//! Not built here yet (F-S8 in docs/CLIENT-WORK.md): muted DMs, times on the list's rows, the
//! DM empty conversation's own words, and more than `Window::MAX_ROWS` rows.

mod dialogs;
mod header;
mod list_mutes;
mod list_screen;
mod picker_view;
mod rows;
mod words;

use gpui::{App, Entity, InteractiveElement};
use kizuna_client_engine::{ConversationIntent, ReadStateIntent};
use kizuna_session::{Intent, Session};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts::{self, ShortcutRegistry};

pub use dialogs::{DmDialogs, DmsEvent};
pub use header::{DmHeaderKeys, dm_header};
pub use list_mutes::WallClock;
pub use list_screen::DmListScreen;
pub use picker_view::{PickerView, PickerViewEvent};
pub use rows::{faces, sidebar_row};

gpui::actions!(
    dms,
    [
        /// Start a DM or a group: the new message picker.
        NewMessage,
        /// Show every direct message.
        AllDirectMessages,
        /// The open group: add people to it; the open DM: make a group from it.
        AddPeople,
        /// Rename the open group.
        RenameGroup,
        /// Leave the open group.
        LeaveGroup,
    ]
);

/// Each view's name in the render counts, and the shortcuts' ids.
pub mod names {
    /// The DM list screen.
    pub const LIST_VIEW: &str = "dm-list";
    /// The new message picker's body.
    pub const PICKER_VIEW: &str = "dm-picker";
    /// ⌘N.
    pub const NEW_MESSAGE: &str = "dms.new-message";
    /// ⌘⇧K.
    pub const ALL_DIRECT_MESSAGES: &str = "dms.all";
}

/// The feature's shortcuts, in the kit's registry (so tooltips, the shortcut sheet and
/// rebinding know them). The category "Navigation" is the kit's tests' (not in docs/04 yet).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const NAVIGATION: &str = "Navigation";
    vec![
        Shortcut::new::<NewMessage>(
            names::NEW_MESSAGE,
            "New message",
            NAVIGATION,
            "secondary-n",
            None,
        ),
        Shortcut::new::<AllDirectMessages>(
            names::ALL_DIRECT_MESSAGES,
            "All direct messages",
            NAVIGATION,
            "secondary-shift-k",
            None,
        ),
    ]
}

/// Registers the shortcuts, unless they are registered already (each window's shell calls
/// it).
pub fn init(cx: &mut App) {
    let registered = cx
        .try_global::<ShortcutRegistry>()
        .is_some_and(|r| r.get(names::NEW_MESSAGE).is_some());
    if !registered {
        shortcuts::register(cx, shortcuts());
        shortcuts::apply(cx);
    }
}

/// Answers the feature's actions on `element` (the host's root, so they reach it from
/// anywhere in the window): the pickers and questions open in `dialogs`.
pub fn on_actions<E: InteractiveElement>(element: E, dialogs: &Entity<DmDialogs>) -> E {
    let (new, all, add, rename, leave) = (
        dialogs.clone(),
        dialogs.clone(),
        dialogs.clone(),
        dialogs.clone(),
        dialogs.clone(),
    );
    element
        .on_action(move |_: &NewMessage, window, cx| {
            new.update(cx, |d, cx| d.new_message(Vec::new(), window, cx));
        })
        .on_action(move |_: &AllDirectMessages, _, cx| {
            all.update(cx, |d, cx| d.all(cx));
        })
        .on_action(move |_: &AddPeople, window, cx| {
            add.update(cx, |d, cx| d.add_people(window, cx));
        })
        .on_action(move |_: &RenameGroup, window, cx| {
            rename.update(cx, |d, cx| d.rename(window, cx));
        })
        .on_action(move |_: &LeaveGroup, window, cx| {
            leave.update(cx, |d, cx| d.leave(window, cx));
        })
}

/// Try again: the DM list's first page.
pub fn retry_dms(session: &Entity<Session>, cx: &mut App) {
    session.update(cx, |s, cx| {
        s.handle(Intent::Conversation(ConversationIntent::FetchDms), cx);
    });
}

/// Asks for the DM list and the read states, unless someone has: what the DM parts show.
pub fn want_dms(session: &Entity<Session>, cx: &mut App) {
    let (dms, reads) = {
        let engine = session.read(cx).engine();
        (engine.dms().wanted(), engine.read_states().wanted())
    };
    if !dms {
        session.update(cx, |s, cx| {
            s.handle(Intent::Conversation(ConversationIntent::FetchDms), cx);
        });
    }
    if !reads {
        session.update(cx, |s, cx| {
            s.handle(Intent::ReadState(ReadStateIntent::FetchReadStates), cx);
        });
    }
}
