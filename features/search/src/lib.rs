//! Search, live (work-list S15; docs/04 §9.9 "Quick switcher" and "Search overlay", CLIENT-WORK
//! V4.8, catalog 12.1–12.3), built from the search models (`kizuna_client_view::search`) and
//! drawn from the kit.
//!
//! - **The quick switcher** (⌘K, [`SwitcherView`] on the kit's `QuickSwitcher` panel): with
//!   nothing typed, the recently opened conversations; typing, the channels of every workspace
//!   loaded here, the DMs and groups and the people known, ranked by the contract's rule at
//!   once, then what the server finds (`search_channels`, the DMs search, the open
//!   workspace's members) merged in. ↑ ↓ move the keyboard's place, Enter or a click opens it
//!   and closes the switcher at once; a channel not joined is joined first, someone with no DM
//!   gets one. Its first results come from what is loaded, so its field never sways.
//! - **The search overlay** (⌘F, the sidebar's field trigger; [`SearchView`] in a large
//!   dialog): Enter searches the messages (`search_messages` takes one search a second, so
//!   typing alone asks nothing); waiting longer than `delay-pending`, the field's icon sways and
//!   "Searching…" is said politely. Filter chips under the field add and take away their words
//!   (`from:`, `in:#`, `has:file`, `after:`); "Mentions me" and the menu of every filter are
//!   coming soon, disabled in place. The results are grouped by channel under headings, each a
//!   tall row: its author's face and name, its time, its excerpt with the matched words marked.
//!   More results load a page at a time. A rule the words break, or the server's refusal, is
//!   said under the field.
//! - **Opening a result** jumps to the message in context (12.3): the host opens its channel
//!   (a thread's reply: its thread in the right panel too) and hands the jump to the channel's
//!   message list ([`SearchEvent::Jump`]), which shows and highlights it.
//!
//! [`SearchHost`] keeps both overlays in one place for the host's window and says where to go
//! with [`SearchEvent`]; the host answers the feature's actions with [`on_actions`].
//!
//! Not built here yet (F-S15 in docs/CLIENT-WORK.md): the From, In and Date pickers (their
//! chips add the words to type after), "Mentions me" and the filter menu (no server filter
//! yet), recent searches and the switcher's recents kept across runs, and a jump inside a
//! thread's replies.

mod clock;
mod host;
mod result_rows;
mod search_view;
mod switcher_rows;
mod switcher_view;

use gpui::{App, Entity, InteractiveElement};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts::{self, ShortcutRegistry};

pub use clock::{Clock, set_clock};
pub use host::{Here, SearchEvent, SearchHost};
pub use kizuna_client_view::search::{Destination, Jump};
pub use search_view::{SearchView, SearchViewEvent};
pub use switcher_view::{SwitcherEvent, SwitcherView};

gpui::actions!(
    search,
    [
        /// Open the quick switcher (⌘K).
        QuickSwitcher,
        /// Search the messages (⌘F).
        SearchMessages,
    ]
);

/// Each view's name in the render counts, and the shortcuts' ids.
pub mod names {
    /// The quick switcher's results.
    pub const SWITCHER_VIEW: &str = "switcher";
    /// The search overlay's body: its field, filters and results.
    pub const SEARCH_VIEW: &str = "search";
    /// ⌘K.
    pub const QUICK_SWITCHER: &str = "search.quick-switcher";
    /// ⌘F.
    pub const SEARCH: &str = "search.messages";
}

/// The feature's shortcuts, in the kit's registry (so tooltips, field triggers, the shortcut
/// sheet and rebinding know them). docs/04 §11's core set: ⌘K quick switcher, ⌘F search.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const MOVING: &str = "Moving around";
    vec![
        Shortcut::new::<QuickSwitcher>(
            names::QUICK_SWITCHER,
            "Quick switcher",
            MOVING,
            "secondary-k",
            None,
        ),
        Shortcut::new::<SearchMessages>(names::SEARCH, "Search", MOVING, "secondary-f", None),
    ]
}

/// Registers the shortcuts, unless they are registered already (each window's shell calls
/// it).
pub fn init(cx: &mut App) {
    let registered = cx
        .try_global::<ShortcutRegistry>()
        .is_some_and(|r| r.get(names::QUICK_SWITCHER).is_some());
    if !registered {
        shortcuts::register(cx, shortcuts());
        shortcuts::apply(cx);
    }
}

/// Answers the feature's actions on `element` (the host's root, so they reach it from
/// anywhere in the window): the overlays open in `host`.
pub fn on_actions<E: InteractiveElement>(element: E, host: &Entity<SearchHost>) -> E {
    let (switcher, search) = (host.clone(), host.clone());
    element
        .on_action(move |_: &QuickSwitcher, window, cx| {
            switcher.update(cx, |h, cx| h.open_switcher(window, cx));
        })
        .on_action(move |_: &SearchMessages, window, cx| {
            search.update(cx, |h, cx| h.open_search(window, cx));
        })
}
