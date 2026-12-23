//! F6 regions (docs/04 §11.2, *Regions*): F6 and Shift-F6 cycle the panes of one window
//! (rail → sidebar → message list → composer → right panel), and each pane remembers its last
//! focused item.
//!
//! v1 skipped a pane that wasn't on screen. v2 keeps every pane reachable in every window
//! size (§5.1): a pane marked [`Regions::set_revealable`] (the collapsed sidebar, the right
//! panel shown as a sheet) is still a stop. F6 gives it focus and reports `reveal`, and the
//! view shows it in the same update, so it draws with focus already inside. A pane that is
//! simply not part of this layout (a closed right panel) is skipped.

use gpui::{App, Context, FocusHandle, InteractiveElement, WeakFocusHandle, Window};

use crate::shortcuts::actions::{NextRegion, PrevRegion};

/// The panes of one window, cycled with F6 and Shift-F6.
///
/// Each pane's container tracks its [`Regions::container`].
pub struct Regions {
    regions: Vec<Region>,
}

struct Region {
    name: &'static str,
    container: FocusHandle,
    last: Option<WeakFocusHandle>,
    /// Where focus lands the first time (the pane's main control).
    entry: Option<WeakFocusHandle>,
    /// Off screen, it is still a stop: F6 lands in it and asks the view to show it.
    revealable: bool,
    /// The entry may not be drawn (a row of a virtual list scrolled away): F6 lands on it all
    /// the same, and the view brings it into view ([`Regions::set_far_entry`]).
    entry_far: bool,
}

/// Where F6 landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landed {
    pub name: &'static str,
    /// The pane wasn't on screen: focus is already in it, and the view shows it now.
    pub reveal: bool,
}

impl Regions {
    /// The panes, in F6 order.
    pub fn new(names: &[&'static str], cx: &mut App) -> Self {
        Self {
            regions: names
                .iter()
                .map(|&name| Region {
                    name,
                    container: cx.focus_handle(),
                    last: None,
                    entry: None,
                    revealable: false,
                    entry_far: false,
                })
                .collect(),
        }
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.regions.iter().position(|r| r.name == name)
    }

    /// The handle the pane's container tracks.
    ///
    /// # Panics
    /// If `name` is not one of the panes (a programming error).
    #[must_use]
    pub fn container(&self, name: &str) -> &FocusHandle {
        match self.regions.iter().find(|r| r.name == name) {
            Some(region) => &region.container,
            None => panic!("no region named {name}"),
        }
    }

    /// The pane holding focus.
    #[must_use]
    pub fn current(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.current_index(window, cx)
            .and_then(|i| self.regions.get(i))
            .map(|r| r.name)
    }

    fn current_index(&self, window: &Window, cx: &App) -> Option<usize> {
        self.regions
            .iter()
            .position(|r| r.container.contains_focused(window, cx))
    }

    /// Where focus lands in pane `name` when nothing there had it before: its main control
    /// (the sidebar's open channel) instead of its first Tab stop. Set it as the view draws;
    /// it follows the control. A pane that can be collapsed should always have one.
    pub fn set_entry(&mut self, name: &str, handle: &FocusHandle) {
        self.entry(name, handle, false);
    }

    /// [`Regions::set_entry`] for a control that may not be drawn now: a row of a virtual
    /// list (the sidebar's open channel, scrolled away). Nothing else in the pane had focus
    /// still drawn, F6 lands on it anyway; the view draws the focused row (the list is told
    /// its handle) and scrolls it into view when focus comes in.
    pub fn set_far_entry(&mut self, name: &str, handle: &FocusHandle) {
        self.entry(name, handle, true);
    }

    fn entry(&mut self, name: &str, handle: &FocusHandle, far: bool) {
        if let Some(region) = self.regions.iter_mut().find(|r| r.name == name) {
            region.entry = Some(handle.downgrade());
            region.entry_far = far;
        }
    }

    /// Whether pane `name`, when not on screen, is still an F6 stop that the view shows on
    /// arrival (a collapsed sidebar, a right panel shown as a sheet).
    pub fn set_revealable(&mut self, name: &str, revealable: bool) {
        if let Some(region) = self.regions.iter_mut().find(|r| r.name == name) {
            region.revealable = revealable;
        }
    }

    /// Moves to the next (or previous) pane, back to where focus last was there, or to its
    /// entry or first control. `None` if no pane can take focus.
    pub fn cycle(&mut self, forward: bool, window: &mut Window, cx: &mut App) -> Option<Landed> {
        let n = self.regions.len();
        let current = self.current_index(window, cx);
        if let Some(region) = current.and_then(|i| self.regions.get_mut(i)) {
            region.last = window.focused(cx).map(|h| h.downgrade());
        }
        (1..=n)
            .map(|k| match (current, forward) {
                (Some(c), true) => (c + k) % n,
                (Some(c), false) => (c + n - k) % n,
                (None, true) => k - 1,
                (None, false) => n - k,
            })
            .find_map(|i| self.enter(i, window, cx))
    }

    /// Focuses pane `name` (where focus last was there, or its entry or first control).
    /// `None` if it is neither on screen nor revealable.
    ///
    /// Use it from `cx.on_focus_lost`: when a pane disappears with focus inside (a sidebar
    /// collapsing in a narrow window), focus moves to the main pane, never to nowhere.
    pub fn focus(&mut self, name: &str, window: &mut Window, cx: &mut App) -> Option<Landed> {
        self.index(name).and_then(|i| self.enter(i, window, cx))
    }

    /// Focus went to nothing (what had it was taken away: a workspace switched, a panel's
    /// content replaced): it lands in the pane that held it, where its last focus or entry
    /// still is, else its first control; else in pane `fallback`. `near` is the closest
    /// ancestor of what had focus that is still drawn (`Window::focus_lost_restore_target`,
    /// read in a `cx.on_focus_lost` listener).
    pub fn recover(
        &mut self,
        near: Option<&FocusHandle>,
        fallback: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Landed> {
        let held = near.and_then(|near| {
            self.regions.iter().position(|r| {
                r.container == *near
                    || (r.container.is_rendered(window) && r.container.contains(near, window))
            })
        });
        held.and_then(|i| self.enter(i, window, cx))
            .or_else(|| self.focus(fallback, window, cx))
    }

    fn enter(&self, index: usize, window: &mut Window, cx: &mut App) -> Option<Landed> {
        let region = self.regions.get(index)?;
        let remembered = || {
            [&region.last, &region.entry]
                .into_iter()
                .filter_map(|h| h.as_ref().and_then(WeakFocusHandle::upgrade))
        };
        if !region.container.is_rendered(window) {
            if !region.revealable {
                return None;
            }
            // Not drawn, so "inside" can't be checked: trust what the pane last had.
            match remembered().next() {
                Some(handle) => window.focus(&handle, cx),
                None => window.focus(&region.container, cx),
            }
            return Some(Landed {
                name: region.name,
                reveal: true,
            });
        }
        let inside =
            |h: &FocusHandle| *h != region.container && region.container.contains(h, window);
        let far = || {
            region
                .entry
                .as_ref()
                .filter(|_| region.entry_far)
                .and_then(WeakFocusHandle::upgrade)
        };
        let found = remembered().find(inside).or_else(far);
        match found {
            Some(handle) => window.focus(&handle, cx),
            None => {
                window.focus(&region.container, cx);
                window.focus_next(cx);
                // Nothing to focus in it (the composer where you may only read): the pane
                // itself keeps focus, so its name and words are read and F6 goes on from it.
                if !region.container.contains_focused(window, cx) {
                    window.focus(&region.container, cx);
                }
            }
        }
        Some(Landed {
            name: region.name,
            reveal: false,
        })
    }
}

/// Shows a revealable pane F6 just landed in: `(view, pane, window, cx)`.
pub type OnReveal<V> = fn(&mut V, &'static str, &mut Window, &mut Context<V>);

/// F6 and Shift-F6 for a window whose [`Regions`] view `V` keeps: put it on the view's root.
/// `on_reveal` shows a pane F6 landed in while it was off screen.
pub fn region_keys<E, V>(
    element: E,
    regions: fn(&mut V) -> &mut Regions,
    on_reveal: OnReveal<V>,
    cx: &mut Context<V>,
) -> E
where
    E: InteractiveElement,
    V: 'static,
{
    let cycle = move |forward: bool| {
        move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
            if let Some(landed) = regions(view).cycle(forward, window, cx) {
                if landed.reveal {
                    on_reveal(view, landed.name, window, cx);
                }
                cx.notify();
            }
        }
    };
    let (next, prev) = (cycle(true), cycle(false));
    element
        .on_action(cx.listener(move |v, _: &NextRegion, w, cx| next(v, w, cx)))
        .on_action(cx.listener(move |v, _: &PrevRegion, w, cx| prev(v, w, cx)))
}
