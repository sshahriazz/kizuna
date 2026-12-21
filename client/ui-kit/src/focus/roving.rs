//! Roving focus (docs/04 §11.2): a composite widget is one Tab stop; arrows, Home and End move
//! inside it, and typing jumps to a matching item.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    App, Context, ElementId, Entity, FocusHandle, InteractiveElement, KeyDownEvent, SharedString,
    Window,
};

use super::{ROVING, ROVING_BOTH, ROVING_ROW, TypeAhead, name_with};
use crate::ActiveTheme as _;
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};

/// A move inside a roving list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Next,
    Prev,
    First,
    Last,
}

/// Which item of a list is active (the one Tab stop). Plain logic, no GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roving {
    len: usize,
    active: usize,
    /// Menus and radio groups wrap around; plain lists stop at the ends.
    wrap: bool,
}

impl Roving {
    #[must_use]
    pub const fn new(len: usize, wrap: bool) -> Self {
        Self {
            len,
            active: 0,
            wrap,
        }
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub const fn active(&self) -> usize {
        self.active
    }

    /// The list grew or shrank: the active item stays inside it.
    pub fn set_len(&mut self, len: usize) {
        self.len = len;
        self.active = self.active.min(len.saturating_sub(1));
    }

    /// Makes `index` active (clamped to the list).
    pub fn select(&mut self, index: usize) -> usize {
        self.active = index.min(self.len.saturating_sub(1));
        self.active
    }

    pub const fn step(&mut self, step: Step) -> usize {
        let last = self.len.saturating_sub(1);
        self.active = match step {
            Step::First => 0,
            Step::Last => last,
            Step::Next if self.active < last => self.active + 1,
            Step::Next if self.wrap => 0,
            Step::Prev if self.active > 0 => self.active - 1,
            Step::Prev if self.wrap => last,
            Step::Next | Step::Prev => self.active,
        };
        self.active
    }
}

/// A roving-focus list: one Tab stop, arrows inside, type-ahead. Keep it in the view that
/// draws the list; give each item [`RovingList::handle`].
pub struct RovingList {
    /// Each item's focus, with what the item is known by (its label, unless set with
    /// [`RovingList::set_keyed`]).
    handles: Vec<(SharedString, FocusHandle)>,
    labels: Vec<SharedString>,
    roving: Roving,
    type_ahead: TypeAhead,
}

impl RovingList {
    /// `labels` are what type-ahead matches against (usually the visible text). Each item's
    /// focus is named `"option:<label>"` for tests ([`super::name`]).
    pub fn new(labels: Vec<SharedString>, wrap: bool, cx: &mut App) -> Self {
        let handles: Vec<(SharedString, FocusHandle)> = labels
            .iter()
            .map(|label| (label.clone(), cx.focus_handle()))
            .collect();
        for (label, handle) in &handles {
            name_with(handle, || format!("option:{label}"), cx);
        }
        Self {
            handles,
            roving: Roving::new(labels.len(), wrap),
            labels,
            type_ahead: TypeAhead::default(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.handles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.handles.is_empty()
    }

    #[must_use]
    pub const fn active(&self) -> usize {
        self.roving.active()
    }

    #[must_use]
    pub fn labels(&self) -> &[SharedString] {
        &self.labels
    }

    /// The handle for item `index` to give its control: only the active item is a Tab stop,
    /// so Tab enters the list once and leaves it on the next press.
    ///
    /// # Panics
    /// If `index` is out of range.
    #[must_use]
    pub fn handle(&self, index: usize) -> FocusHandle {
        self.handles[index]
            .1
            .clone()
            .tab_stop(index == self.roving.active())
    }

    /// The item holding focus, if any.
    #[must_use]
    pub fn focused(&self, window: &Window) -> Option<usize> {
        self.handles.iter().position(|(_, h)| h.is_focused(window))
    }

    /// Follows focus moved by other means (a click): call at the start of `render`.
    pub fn sync(&mut self, window: &Window) {
        if let Some(index) = self.focused(window) {
            self.roving.select(index);
        }
    }

    /// The items are now `labels` (a sidebar section collapsed or expanded, a toolbar's tools
    /// changed). An item whose label stays keeps its handle, so focus on it stays put and it
    /// stays the active item (WAI-ARIA: focus is never lost); new items get new handles.
    pub fn set_labels(&mut self, labels: Vec<SharedString>, cx: &mut App) {
        self.set_keyed(labels.clone(), labels, cx);
    }

    /// The items are now those known by `keys` (unique: a card's id), labelled `labels` (what
    /// type-ahead matches and focus is named by, which several items may share). An item whose
    /// key stays keeps its handle, as in [`RovingList::set_labels`].
    ///
    /// A new key where the old item's key is gone takes that item's handle: an item of a long
    /// list known by its place until it is built (`"row:12"`), then by what it is, keeps its
    /// focus as it is built or forgotten (the sidebar's rows, G146), so a list that registers
    /// its items' handles once (GPUI's `ListState::splice_focusable`) needn't again.
    pub fn set_keyed(&mut self, keys: Vec<SharedString>, labels: Vec<SharedString>, cx: &mut App) {
        debug_assert_eq!(keys.len(), labels.len(), "a label for each key");
        let same_keys = keys.iter().eq(self.handles.iter().map(|(k, _)| k));
        if same_keys && labels == self.labels {
            return;
        }
        let active = self.handles.get(self.roving.active()).cloned();
        let new: HashSet<&SharedString> = keys.iter().collect();
        // The items whose keys stay, by key; the handles of those gone, by their place.
        let old = std::mem::take(&mut self.handles);
        let mut kept: HashMap<SharedString, FocusHandle> = HashMap::with_capacity(old.len());
        let mut freed: Vec<Option<FocusHandle>> = Vec::with_capacity(old.len());
        for (key, handle) in old {
            if new.contains(&key) {
                kept.insert(key, handle);
                freed.push(None);
            } else {
                freed.push(Some(handle));
            }
        }
        self.handles = keys
            .iter()
            .zip(&labels)
            .enumerate()
            .map(|(i, (key, label))| {
                let handle = kept
                    .remove(key)
                    .or_else(|| freed.get_mut(i).and_then(Option::take))
                    .unwrap_or_else(|| cx.focus_handle());
                name_with(&handle, || format!("option:{label}"), cx);
                (key.clone(), handle)
            })
            .collect();
        // The active item stays active: by its key, or by its handle once another key took it.
        let index = active
            .and_then(|(key, handle)| {
                keys.iter()
                    .position(|k| *k == key)
                    .or_else(|| self.handles.iter().position(|(_, h)| *h == handle))
            })
            .unwrap_or(0);
        self.roving.set_len(keys.len());
        self.roving.select(index);
        self.labels = labels;
        self.type_ahead.reset();
    }

    /// Makes `index` active without moving focus (the current selection, say).
    pub fn select(&mut self, index: usize) {
        self.roving.select(index);
    }

    /// Makes `index` active and focuses it.
    pub fn focus(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        let index = self.roving.select(index);
        if let Some((_, handle)) = self.handles.get(index) {
            window.focus(handle, cx);
        }
    }

    /// Focuses the active item (a key moved focus into the list from outside it).
    pub fn focus_active(&mut self, window: &mut Window, cx: &mut App) {
        let index = self.roving.active();
        self.focus(index, window, cx);
    }

    /// Moves inside the list and focuses the new item.
    pub fn go(&mut self, step: Step, window: &mut Window, cx: &mut App) -> usize {
        self.sync(window);
        self.type_ahead.reset();
        let index = self.roving.step(step);
        self.focus(index, window, cx);
        index
    }

    /// Type-ahead: jumps to the next item starting with what was typed.
    pub fn type_ahead(&mut self, typed: &str, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.sync(window);
        let now = cx.background_executor().now();
        let reset = cx.theme().motion.delay.type_ahead;
        let index = self
            .type_ahead
            .find(typed, now, reset, &self.labels, self.active())?;
        self.focus(index, window, cx);
        Some(index)
    }
}

/// List direction: which arrows move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// ↑ ↓ (lists, menus, the rail).
    Vertical,
    /// ← → (tabs, toolbars, segmented controls).
    Horizontal,
    /// Both (radio groups, WAI-ARIA).
    Both,
}

impl Axis {
    /// The key context whose arrows move in this direction: put it on the list's container.
    #[must_use]
    pub const fn key_context(self) -> &'static str {
        match self {
            Self::Vertical => ROVING,
            Self::Horizontal => ROVING_ROW,
            Self::Both => ROVING_BOTH,
        }
    }
}

/// Called after the active item changed: `(view, index, window, cx)`.
pub type OnMove<V> = fn(&mut V, usize, &mut Window, &mut Context<V>);

/// Makes `element` the container of a roving list kept in view `V`.
///
/// Arrow keys, Home and End move between items; typing a letter jumps to the next item
/// starting with it. `on_move` runs after every move (a radio group selects there; a list may
/// preview).
pub fn roving<E, V>(
    element: E,
    axis: Axis,
    list: fn(&mut V) -> &mut RovingList,
    on_move: OnMove<V>,
    cx: &mut Context<V>,
) -> E
where
    E: InteractiveElement,
    V: 'static,
{
    let step = move |step: Step| {
        move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
            let index = list(view).go(step, window, cx);
            on_move(view, index, window, cx);
            cx.notify();
        }
    };
    let (next, prev, first, last) = (
        step(Step::Next),
        step(Step::Prev),
        step(Step::First),
        step(Step::Last),
    );
    element
        .key_context(axis.key_context())
        .on_action(cx.listener(move |v, _: &SelectNext, w, cx| next(v, w, cx)))
        .on_action(cx.listener(move |v, _: &SelectPrev, w, cx| prev(v, w, cx)))
        .on_action(cx.listener(move |v, _: &SelectFirst, w, cx| first(v, w, cx)))
        .on_action(cx.listener(move |v, _: &SelectLast, w, cx| last(v, w, cx)))
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, w, cx| {
            let Some(typed) = typed_letter(event) else {
                return;
            };
            if let Some(index) = list(v).type_ahead(typed, w, cx) {
                on_move(v, index, w, cx);
                cx.stop_propagation();
                cx.notify();
            }
        }))
}

/// The roving list of a stateless element (a toolbar's tools, a list box drawn by
/// `RenderOnce`), kept beside it under its element `id` for items named `labels`. When they
/// change, items whose labels stay keep their handles ([`RovingList::set_labels`]), so focus
/// on them stays. Follows focus moved by a click. A view that draws many items (the sidebar) keeps its own [`RovingList`] and uses
/// [`roving`], so nothing is collected each frame.
pub fn keyed(
    id: &ElementId,
    labels: Vec<SharedString>,
    wrap: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<RovingList> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("roving"));
    let fresh = labels.clone();
    let state = window.use_keyed_state(key, cx, move |_, cx| RovingList::new(fresh, wrap, cx));
    if state.read(cx).labels() != labels.as_slice() {
        state.update(cx, |list, cx| list.set_labels(labels, cx));
    }
    state.update(cx, |list, _| list.sync(window));
    state
}

/// Makes `element` the container of a [`keyed`] roving list: the arrows of `axis`, Home and End
/// move between its items (no type-ahead: a toolbar's letters are its tools' shortcuts).
pub fn keyed_keys<E: InteractiveElement>(element: E, axis: Axis, list: &Entity<RovingList>) -> E {
    let step = |step: Step| {
        let list = list.clone();
        move |window: &mut Window, cx: &mut App| {
            list.update(cx, |list, cx| {
                list.go(step, window, cx);
            });
        }
    };
    let (next, prev) = (step(Step::Next), step(Step::Prev));
    let (first, last) = (step(Step::First), step(Step::Last));
    element
        .key_context(axis.key_context())
        .on_action(move |_: &SelectNext, window, cx| next(window, cx))
        .on_action(move |_: &SelectPrev, window, cx| prev(window, cx))
        .on_action(move |_: &SelectFirst, window, cx| first(window, cx))
        .on_action(move |_: &SelectLast, window, cx| last(window, cx))
}

/// The printable letter or digit of a plain keystroke (no ⌘, Ctrl, ⌥ or fn), for type-ahead.
#[must_use]
pub fn typed_letter(event: &KeyDownEvent) -> Option<&str> {
    let keystroke = &event.keystroke;
    let m = &keystroke.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return None;
    }
    keystroke
        .key_char
        .as_deref()
        .filter(|c| c.chars().count() == 1 && c.chars().all(char::is_alphanumeric))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roving_moves_stop_at_the_ends_unless_wrapping() {
        let mut list = Roving::new(3, false);
        assert_eq!(list.step(Step::Prev), 0);
        assert_eq!(list.step(Step::Next), 1);
        assert_eq!(list.step(Step::Last), 2);
        assert_eq!(list.step(Step::Next), 2);
        assert_eq!(list.step(Step::First), 0);

        let mut radios = Roving::new(3, true);
        assert_eq!(radios.step(Step::Prev), 2);
        assert_eq!(radios.step(Step::Next), 0);

        list.select(2);
        list.set_len(1);
        assert_eq!(list.active(), 0, "clamped when the list shrinks");
        let mut empty = Roving::new(0, true);
        assert_eq!(empty.step(Step::Next), 0);
    }

    #[gpui::test]
    fn keyed_items_keep_focus_when_labels_repeat(cx: &mut gpui::TestAppContext) {
        let key = |k: &'static str| SharedString::new_static(k);
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let mut list = RovingList::new(Vec::new(), false, cx);
            let same = vec![key("Dark mode"), key("Dark mode")];
            list.set_keyed(vec![key("a"), key("b")], same.clone(), cx);
            list.focus(1, window, cx);
            let second = list.handle(1);

            // Relabelled: focus stays on the second, the active one.
            let renamed = vec![key("Dark mode"), key("Dark mode, again")];
            list.set_keyed(vec![key("a"), key("b")], renamed, cx);
            assert_eq!(list.active(), 1);
            assert_eq!(list.handle(1), second);
            assert!(list.handle(1).is_focused(window));

            // Moved first: still it, by its key, not its label.
            list.set_keyed(vec![key("b"), key("a")], same, cx);
            assert_eq!(list.active(), 0);
            assert!(list.handle(0).is_focused(window));
        });
    }

    #[gpui::test]
    fn an_item_known_by_its_place_keeps_its_focus_as_it_is_built(cx: &mut gpui::TestAppContext) {
        let key = |k: &'static str| SharedString::new_static(k);
        let blank = || vec![key(""); 3];
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let mut list = RovingList::new(Vec::new(), false, cx);
            list.set_keyed(vec![key("a"), key("row:1"), key("row:2")], blank(), cx);
            list.focus(1, window, cx);
            let second = list.handle(1);

            // Built: known by what it is now, the same handle, still focused.
            list.set_keyed(vec![key("a"), key("general"), key("row:2")], blank(), cx);
            assert_eq!(list.handle(1), second);
            assert!(list.handle(1).is_focused(window));
            assert_eq!(list.active(), 1);

            // Forgotten again (scrolled far away): its place keeps the handle.
            list.set_keyed(vec![key("a"), key("row:1"), key("row:2")], blank(), cx);
            assert_eq!(list.handle(1), second);

            // A key that stays keeps its own handle wherever it moves.
            list.set_keyed(vec![key("a"), key("general"), key("row:2")], blank(), cx);
            list.set_keyed(vec![key("general"), key("a"), key("row:2")], blank(), cx);
            assert_eq!(list.handle(0), second);
            assert!(list.handle(0).is_focused(window));
        });
    }
}
