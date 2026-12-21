//! Tab stops for the controls of a list's lines (a member's role boxes, a held message's
//! Approve and Reject, a channel's slow mode), keyed by what each line is about (its role,
//! message, person or channel), never by its place: a line that goes takes its stops with it,
//! so focus can't slide onto the same button of the line that moved up. Made as the list
//! grows and kept while the line lives.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use gpui::{App, Context, FocusHandle, Window};

/// A page's tab stops for its lines' controls, by `K` (the control and the line's item).
pub(crate) struct Keyed<K>(RefCell<HashMap<K, FocusHandle>>);

impl<K> Default for Keyed<K> {
    fn default() -> Self {
        Self(RefCell::new(HashMap::new()))
    }
}

impl<K: Hash + Eq + Clone> Keyed<K> {
    /// The tab stop of `key`.
    pub(crate) fn get(&self, key: K, cx: &mut App) -> FocusHandle {
        self.0
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// The focus handle of `key`, not a Tab stop: a line focus is put on (the next line, once
    /// the one acted on is gone).
    pub(crate) fn untabbed(&self, key: K, cx: &mut App) -> FocusHandle {
        self.0
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// Drops the stops whose line is gone (`live` says no); the one that held focus, if one
    /// did: its owner puts focus somewhere safe.
    pub(crate) fn prune(&self, live: impl Fn(&K) -> bool, window: &Window) -> Option<K> {
        let mut focused = None;
        self.0.borrow_mut().retain(|key, handle| {
            let keep = live(key);
            if !keep && handle.is_focused(window) {
                focused = Some(key.clone());
            }
            keep
        });
        focused
    }
}

/// After the frame, focus to `to` (a list, or the page): where focus goes when the line that
/// held it is gone.
pub(crate) fn refocus<V: 'static>(to: &FocusHandle, window: &mut Window, cx: &mut Context<V>) {
    let to = to.clone();
    cx.defer_in(window, move |_, window, cx| window.focus(&to, cx));
}
