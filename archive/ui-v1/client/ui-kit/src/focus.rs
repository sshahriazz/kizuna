//! Keyboard focus (§11.1): the pieces every view uses so the whole app works
//! without a pointer.
//!
//! - [`RovingList`]: a list, menu, rail or radio group is **one** tab stop;
//!   arrows, Home and End move inside it, and typing jumps to a matching item.
//! - [`Regions`]: F6 / Shift-F6 cycle between the panes of a window and come
//!   back to where focus was in each.
//! - [`FocusReturn`]: an overlay remembers what was focused and gives focus back
//!   when it closes.
//! - [`trap_next`] / [`trap_prev`]: Tab and Shift-Tab stay inside a modal. Only
//!   modals trap focus; everywhere else Tab, F6 or Esc always leave.
//!
//! Focus state is per window (it lives in the window's views); only the shortcut
//! registry and the theme are app-wide.

use std::time::{Duration, Instant};

use gpui::{
    App, Context, FocusHandle, InteractiveElement, KeyDownEvent, SharedString, WeakFocusHandle,
    Window,
};

use crate::{SelectFirst, SelectLast, SelectNext, SelectPrev};

/// Key context of a vertical roving list (↑ ↓ Home End).
pub const ROVING: &str = "Roving";
/// Key context of a list moved by both ↑ ↓ and ← → (radio groups).
const ROVING_BOTH: &str = "Roving RovingRow";
/// Key context of a horizontal roving list (← → Home End).
pub const ROVING_ROW: &str = "RovingRow";

/// A move inside a roving list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Next,
    Prev,
    First,
    Last,
}

/// Which item of a list is active (the one tab stop). Pure logic, no GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roving {
    len: usize,
    active: usize,
    /// Menus and radio groups wrap around; plain lists stop at the ends.
    wrap: bool,
}

impl Roving {
    #[must_use]
    pub fn new(len: usize, wrap: bool) -> Self {
        Self {
            len,
            active: 0,
            wrap,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    pub fn set_len(&mut self, len: usize) {
        self.len = len;
        self.active = self.active.min(len.saturating_sub(1));
    }

    /// Makes `index` active (clamped to the list).
    pub fn select(&mut self, index: usize) -> usize {
        self.active = index.min(self.len.saturating_sub(1));
        self.active
    }

    pub fn step(&mut self, step: Step) -> usize {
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

/// Type-ahead: typing letters jumps to the next item whose label starts with them.
#[derive(Debug, Default, Clone)]
pub struct TypeAhead {
    typed: String,
    last: Option<Instant>,
}

impl TypeAhead {
    /// Typing pauses longer than this start a new search.
    pub const RESET: Duration = Duration::from_secs(1);

    /// Starts a new search (after an arrow key or a click).
    pub fn reset(&mut self) {
        self.typed.clear();
        self.last = None;
    }

    /// Adds `typed` and returns the item to jump to, if any.
    ///
    /// One letter (or the same letter repeated) cycles through the items that
    /// start with it, beginning after `current`; a longer prefix keeps the current
    /// item while it still matches.
    pub fn find<S: AsRef<str>>(
        &mut self,
        typed: &str,
        now: Instant,
        labels: &[S],
        current: usize,
    ) -> Option<usize> {
        if self
            .last
            .is_none_or(|last| now.duration_since(last) > Self::RESET)
        {
            self.typed.clear();
        }
        self.last = Some(now);
        self.typed.push_str(&typed.to_lowercase());

        let n = labels.len();
        let first = self.typed.chars().next()?;
        let repeated = self.typed.chars().all(|c| c == first);
        let (needle, start) = if repeated {
            (first.to_string(), current + 1)
        } else {
            (self.typed.clone(), current)
        };
        (0..n)
            .map(|k| (start + k) % n)
            .find(|&i| labels[i].as_ref().to_lowercase().starts_with(&needle))
    }
}

/// A roving-focus list: one tab stop, arrows inside, type-ahead.
pub struct RovingList {
    handles: Vec<FocusHandle>,
    labels: Vec<SharedString>,
    roving: Roving,
    type_ahead: TypeAhead,
}

impl RovingList {
    /// `labels` are what type-ahead matches against (usually the visible text).
    /// Each item's focus is named `"option:<label>"` for tests ([`name`]).
    pub fn new(labels: Vec<SharedString>, wrap: bool, cx: &mut App) -> Self {
        let handles: Vec<FocusHandle> = labels.iter().map(|_| cx.focus_handle()).collect();
        for (handle, label) in handles.iter().zip(&labels) {
            name(handle, format!("option:{label}"), cx);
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
    pub fn active(&self) -> usize {
        self.roving.active()
    }

    #[must_use]
    pub fn labels(&self) -> &[SharedString] {
        &self.labels
    }

    /// The handle for item `index` to `track_focus` with: only the active item
    /// is a tab stop, so Tab enters the list once and leaves it on the next press.
    ///
    /// # Panics
    /// If `index` is out of range.
    #[must_use]
    pub fn handle(&self, index: usize) -> FocusHandle {
        self.handles[index]
            .clone()
            .tab_stop(index == self.roving.active())
    }

    /// The item holding focus, if any.
    #[must_use]
    pub fn focused(&self, window: &Window) -> Option<usize> {
        self.handles.iter().position(|h| h.is_focused(window))
    }

    /// Follows focus moved by other means (a click): call at the start of render.
    pub fn sync(&mut self, window: &Window) {
        if let Some(index) = self.focused(window) {
            self.roving.select(index);
        }
    }

    /// Makes `index` active without moving focus (e.g. the current selection).
    pub fn select(&mut self, index: usize) {
        self.roving.select(index);
    }

    /// Makes `index` active and focuses it.
    pub fn focus(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        if self.is_empty() {
            return;
        }
        let index = self.roving.select(index);
        window.focus(&self.handles[index], cx);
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
        let index = self
            .type_ahead
            .find(typed, Instant::now(), &self.labels, self.active())?;
        self.focus(index, window, cx);
        Some(index)
    }
}

/// List direction: which arrows move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// ↑ ↓ (lists, menus, the rail).
    Vertical,
    /// ← → (tabs, toolbars).
    Horizontal,
    /// Both (radio groups, WAI-ARIA).
    Both,
}

/// Called after the active item changed: `(view, index, window, cx)`.
pub type OnMove<V> = fn(&mut V, usize, &mut Window, &mut Context<V>);

/// Makes `element` the container of a roving list stored in view `V`.
///
/// Arrow keys, Home and End move between items; typing a letter jumps to the
/// next item starting with it. `on_move` runs after every move (a radio group
/// selects there; a list may preview).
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
        .key_context(match axis {
            Axis::Vertical => ROVING,
            Axis::Horizontal => ROVING_ROW,
            Axis::Both => ROVING_BOTH,
        })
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

/// The printable character of a plain keystroke (no ⌘ / Ctrl / ⌥), for type-ahead.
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

/// The panes of one window, cycled with F6 / Shift-F6.
///
/// Each region's container must `track_focus` its [`Regions::container`]. A
/// region that is not on screen (e.g. the sidebar in a compact window) is skipped.
pub struct Regions {
    regions: Vec<Region>,
}

struct Region {
    name: &'static str,
    container: FocusHandle,
    last: Option<WeakFocusHandle>,
    /// Where focus lands the first time (the pane's main control).
    entry: Option<WeakFocusHandle>,
}

impl Regions {
    pub fn new(names: &[&'static str], cx: &mut App) -> Self {
        Self {
            regions: names
                .iter()
                .map(|&name| Region {
                    name,
                    container: cx.focus_handle(),
                    last: None,
                    entry: None,
                })
                .collect(),
        }
    }

    /// The handle the region's container tracks.
    ///
    /// # Panics
    /// If `name` is not one of the regions (a programming error).
    #[must_use]
    pub fn container(&self, name: &str) -> &FocusHandle {
        match self.regions.iter().find(|r| r.name == name) {
            Some(region) => &region.container,
            None => panic!("no region named {name}"),
        }
    }

    /// The region holding focus.
    #[must_use]
    pub fn current(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.current_index(window, cx).map(|i| self.regions[i].name)
    }

    fn current_index(&self, window: &Window, cx: &App) -> Option<usize> {
        self.regions
            .iter()
            .position(|r| r.container.contains_focused(window, cx))
    }

    /// Where focus lands in region `name` when nothing there had it before:
    /// its main control (the sidebar's open channel), instead of its first
    /// tab stop. Set it as the view renders; it follows the control.
    pub fn set_entry(&mut self, name: &str, handle: &FocusHandle) {
        if let Some(region) = self.regions.iter_mut().find(|r| r.name == name) {
            region.entry = Some(handle.downgrade());
        }
    }

    /// Moves to the next (or previous) region that is on screen, back to where
    /// focus last was there, or to its first control. Returns the region's name.
    pub fn cycle(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<&'static str> {
        let n = self.regions.len();
        let current = self.current_index(window, cx);
        if let Some(i) = current {
            self.regions[i].last = window.focused(cx).map(|h| h.downgrade());
        }
        for k in 1..=n {
            let i = match (current, forward) {
                (Some(c), true) => (c + k) % n,
                (Some(c), false) => (c + n - k) % n,
                (None, true) => k - 1,
                (None, false) => n - k,
            };
            if self.enter(i, window, cx) {
                return Some(self.regions[i].name);
            }
        }
        None
    }

    /// Focuses region `name` (where focus last was there, or its first control).
    /// Returns `false` if it is not on screen.
    ///
    /// Use it from `cx.on_focus_lost`: when a pane disappears with focus inside
    /// (a sidebar collapsing in a narrow window), focus lands somewhere useful
    /// instead of nowhere.
    pub fn focus(&mut self, name: &str, window: &mut Window, cx: &mut App) -> bool {
        self.regions
            .iter()
            .position(|r| r.name == name)
            .is_some_and(|i| self.enter(i, window, cx))
    }

    fn enter(&self, index: usize, window: &mut Window, cx: &mut App) -> bool {
        let region = &self.regions[index];
        if !region.container.is_rendered(window) {
            return false;
        }
        let inside =
            |h: &FocusHandle| *h != region.container && region.container.contains(h, window);
        let remembered = region
            .last
            .as_ref()
            .and_then(WeakFocusHandle::upgrade)
            .filter(inside)
            .or_else(|| {
                region
                    .entry
                    .as_ref()
                    .and_then(WeakFocusHandle::upgrade)
                    .filter(inside)
            });
        match remembered {
            Some(handle) => window.focus(&handle, cx),
            None => {
                window.focus(&region.container, cx);
                window.focus_next(cx);
            }
        }
        true
    }
}

/// Remembers what had focus before an overlay opened, to give it back on close.
#[derive(Debug, Default)]
pub struct FocusReturn(Option<WeakFocusHandle>);

impl FocusReturn {
    pub fn capture(&mut self, window: &Window, cx: &App) {
        self.0 = window.focused(cx).map(|h| h.downgrade());
    }

    /// Focuses what was captured. Returns `false` if it no longer exists.
    pub fn restore(&mut self, window: &mut Window, cx: &mut App) -> bool {
        match self.0.take().and_then(|h| h.upgrade()) {
            Some(handle) => {
                window.focus(&handle, cx);
                true
            }
            None => false,
        }
    }
}

/// Tab inside a modal: the next tab stop in `container`, wrapping to its first.
pub fn trap_next(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_next(cx);
    if !container.contains_focused(window, cx) {
        window.focus(container, cx);
        window.focus_next(cx);
        if !container.contains_focused(window, cx) {
            window.focus(container, cx);
        }
    }
}

/// Shift-Tab inside a modal: the previous tab stop in `container`, wrapping to its last.
pub fn trap_prev(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_prev(cx);
    if container.contains_focused(window, cx) && !container.is_focused(window) {
        return;
    }
    // Walk forward from the container to find its last tab stop.
    window.focus(container, cx);
    let mut last = None;
    for _ in 0..512 {
        window.focus_next(cx);
        let focused = window.focused(cx);
        if !container.contains_focused(window, cx) || focused == last {
            break;
        }
        last = focused;
    }
    window.focus(last.as_ref().unwrap_or(container), cx);
}

// ── names, for tests ────────────────────────────────────────────────────────

/// What each focusable control is called (`"button:Retry"`), recorded as
/// controls render. Debug builds only: release builds record nothing.
#[derive(Default)]
struct Names(Vec<(WeakFocusHandle, SharedString)>);

impl gpui::Global for Names {}

/// Records that `handle` belongs to the control `name` (`"kind:label"`), so
/// tests can ask what has focus ([`focused_name`]) on any screen. The kit's
/// controls call this themselves; call it for focusable things you build.
pub fn name(handle: &FocusHandle, name: impl Into<SharedString>, cx: &mut App) {
    if !cfg!(debug_assertions) {
        return;
    }
    let name = name.into();
    let names = cx.default_global::<Names>();
    if let Some(entry) = names.0.iter_mut().find(|(h, _)| h == handle) {
        entry.1 = name;
        return;
    }
    // Forget controls that are gone, now and then.
    if names.0.len() >= 512 && names.0.len().is_power_of_two() {
        names.0.retain(|(h, _)| h.upgrade().is_some());
    }
    names.0.push((handle.downgrade(), name));
}

/// [`name`], built only when names are kept (debug builds): for names
/// formatted each frame, which release builds would otherwise format and
/// throw away.
pub fn name_with(handle: &FocusHandle, name: impl FnOnce() -> String, cx: &mut App) {
    if cfg!(debug_assertions) {
        self::name(handle, name(), cx);
    }
}

/// [`name_with`] unless `handle` already has a name: what a component
/// calls itself when its caller hasn't named it (callers draw first).
pub(crate) fn name_unless_named(handle: &FocusHandle, name: impl FnOnce() -> String, cx: &mut App) {
    if cfg!(debug_assertions)
        && !cx
            .try_global::<Names>()
            .is_some_and(|names| names.0.iter().any(|(h, _)| h == handle))
    {
        self::name(handle, name(), cx);
    }
}

/// The name of the focused control (see [`name`]), if it has one.
#[must_use]
pub fn focused_name(window: &Window, cx: &App) -> Option<SharedString> {
    let focused = window.focused(cx)?;
    cx.try_global::<Names>()?
        .0
        .iter()
        .find(|(h, _)| *h == focused)
        .map(|(_, n)| n.clone())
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

    #[test]
    fn type_ahead_cycles_and_matches_prefixes() {
        let labels = ["general", "design", "dev-ops", "Deploys", "music"];
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut ta = TypeAhead::default();
        // One letter: the next match after the current item, cycling.
        assert_eq!(ta.find("d", ms(0), &labels, 0), Some(1));
        assert_eq!(ta.find("d", ms(100), &labels, 1), Some(2), "dd cycles");
        assert_eq!(
            ta.find("d", ms(200), &labels, 2),
            Some(3),
            "case-insensitive"
        );
        assert_eq!(ta.find("d", ms(300), &labels, 3), Some(1), "wraps");
        // A pause starts over; a longer prefix keeps the current item if it matches.
        assert_eq!(ta.find("d", ms(2000), &labels, 4), Some(1));
        assert_eq!(ta.find("e", ms(2100), &labels, 1), Some(1));
        assert_eq!(ta.find("p", ms(2200), &labels, 1), Some(3), "dep → Deploys");
        assert_eq!(ta.find("x", ms(5000), &labels, 0), None);
        assert_eq!(TypeAhead::default().find("a", t0, &[] as &[&str], 0), None);
    }
}
