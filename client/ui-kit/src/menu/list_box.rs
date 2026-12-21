//! The list box (docs/04 §9.9 "Menu": "a list box has the same rows with focus staying in its
//! field; its current row is `bg-hover`"; WAI-ARIA listbox): one Tab stop, the list itself,
//! which keeps focus while ↑ ↓ Home End and typed letters move its current row. The current
//! row is the list's active descendant (heard as focused), `bg-hover`, with the ring inside it
//! when focus came from the keyboard; the chosen option has `check` and is heard as selected.
//! Enter, Space or a click chooses; a disabled option is reachable and can't be chosen
//! (§10.3). Long lists scroll themselves to keep the current row in view.
//!
//! Its state ([`ListBoxState`]) is an entity its owner keeps (a select's open list keeps one).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::entry::ListOption;
use super::panel;
use super::row::Row;
use crate::ActiveTheme as _;
use crate::focus::{ROVING, Roving, Step, TypeAhead, typed_letter};
use crate::press::Press;
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};
use crate::traits::{Clickable as _, Selectable as _};

/// Runs when an option is chosen, with its index.
pub type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A list box's options, its chosen one and where its keyboard is.
pub struct ListBoxState {
    options: Vec<ListOption>,
    chosen: Option<usize>,
    current: Roving,
    type_ahead: TypeAhead,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl ListBoxState {
    /// `options`, `chosen` marked; the current row starts on the chosen one (or the first).
    pub fn new(options: Vec<ListOption>, chosen: Option<usize>, cx: &mut Context<Self>) -> Self {
        let mut current = Roving::new(options.len(), false);
        current.select(chosen.unwrap_or(0));
        Self {
            chosen: chosen.filter(|&i| i < options.len()),
            options,
            current,
            type_ahead: TypeAhead::default(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    #[must_use]
    pub fn options(&self) -> &[ListOption] {
        &self.options
    }

    /// The options changed: the current row and the choice stay inside them.
    pub fn set_options(&mut self, options: Vec<ListOption>) {
        self.current.set_len(options.len());
        self.chosen = self.chosen.filter(|&i| i < options.len());
        self.options = options;
    }

    #[must_use]
    pub const fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    pub fn set_chosen(&mut self, chosen: Option<usize>) {
        self.chosen = chosen.filter(|&i| i < self.options.len());
    }

    /// The keyboard's row.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current.active()
    }

    /// The list's focus: it holds it while its rows are moved through.
    #[must_use]
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Moves the current row and keeps it in view.
    pub fn step(&mut self, step: Step) -> usize {
        self.type_ahead.reset();
        let index = self.current.step(step);
        self.reveal(index);
        index
    }

    /// Makes `index` current (clamped) and keeps it in view.
    pub fn go_to(&mut self, index: usize) -> usize {
        let index = self.current.select(index);
        self.reveal(index);
        index
    }

    /// Type-ahead: the next option starting with what was typed, as of `now`; a pause longer
    /// than `reset` (`delay-type-ahead`) starts over.
    pub fn type_ahead(
        &mut self,
        typed: &str,
        now: std::time::Instant,
        reset: std::time::Duration,
    ) -> Option<usize> {
        let labels: Vec<&str> = self.options.iter().map(|o| o.label.as_ref()).collect();
        let found = self
            .type_ahead
            .find(typed, now, reset, &labels, self.current())?;
        Some(self.go_to(found))
    }

    /// The current option, if it can be chosen: chooses it.
    fn pick_current(&mut self) -> Option<usize> {
        let index = self.current();
        let usable = self.options.get(index).is_some_and(|o| !o.disabled);
        usable.then(|| {
            self.chosen = Some(index);
            index
        })
    }

    fn reveal(&self, index: usize) {
        if index < self.options.len() {
            self.scroll.scroll_to_item(index);
        }
    }
}

/// A list box. Build it with [`list_box`].
#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    label: SharedString,
    state: Entity<ListBoxState>,
    on_pick: Option<OnPick>,
    max_height: Option<Pixels>,
}

/// A list box named `label` for screen readers ("Sort by"), with element `id`, drawing
/// `state`.
#[must_use]
pub fn list_box(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: &Entity<ListBoxState>,
) -> ListBox {
    ListBox {
        id: id.into(),
        label: label.into(),
        state: state.clone(),
        on_pick: None,
        max_height: None,
    }
}

impl ListBox {
    /// What choosing an option does (it is marked chosen first).
    #[must_use]
    pub fn on_pick(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(handler));
        self
    }

    /// Scrolls once its rows are taller than `height` (a theme value); a menu's rows' height
    /// by default.
    #[must_use]
    pub const fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }
}

/// Chooses option `index` of `state` (unless it is disabled) and tells the owner.
fn pick(state: &Entity<ListBoxState>, on_pick: Option<&OnPick>, window: &mut Window, cx: &mut App) {
    let picked = state.update(cx, |s, cx| {
        cx.notify();
        s.pick_current()
    });
    if let (Some(index), Some(on_pick)) = (picked, on_pick) {
        on_pick(index, window, cx);
    }
}

impl RenderOnce for ListBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (focus, options, chosen, current, scroll) = {
            let s = self.state.read(cx);
            let o = s.options.clone();
            (s.focus.clone(), o, s.chosen, s.current(), s.scroll.clone())
        };
        let focused = focus.contains_focused(window, cx);
        let keyboard = focused && crate::focus::rings_shown(window, cx);
        let count = options.len();
        let rows = options.into_iter().enumerate().map(|(i, option)| {
            let is_current = focused && i == current;
            let row = Row {
                icon: option.icon,
                detail: option.detail,
                check: chosen == Some(i),
                disabled: option.disabled,
                current: is_current,
                ..Row::new(format!("{}-option-{i}", self.id), option.label)
            };
            let (state, on_pick) = (self.state.clone(), self.on_pick.clone());
            let hovered = self.state.clone();
            let press = Press::default()
                .selected(chosen == Some(i))
                .shows_focus(keyboard && is_current)
                .on_hover(move |on, _, cx| {
                    if *on {
                        hovered.update(cx, |s, cx| {
                            s.go_to(i);
                            cx.notify();
                        });
                    }
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    state.update(cx, |s, _| s.go_to(i));
                    pick(&state, on_pick.as_ref(), window, cx);
                });
            let el = row
                .live(Role::ListBoxOption, press, window, cx)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count);
            if is_current {
                el.aria_active_descendant().into_any_element()
            } else {
                el.into_any_element()
            }
        });
        let max_height = self
            .max_height
            .unwrap_or_else(|| panel::rows_height(&theme));
        let rows = panel::rows("rows", rows.collect(), max_height, &scroll);
        let step = |step: Step| {
            let state = self.state.clone();
            move |cx: &mut App| {
                state.update(cx, |s, cx| {
                    s.step(step);
                    cx.notify();
                });
            }
        };
        let (next, prev, first, last) = (
            step(Step::Next),
            step(Step::Prev),
            step(Step::First),
            step(Step::Last),
        );
        let typed = self.state.clone();
        let (state, on_pick) = (self.state, self.on_pick);
        div()
            .id(self.id)
            .role(Role::ListBox)
            .aria_label(self.label)
            .track_focus(&focus)
            .key_context(ROVING)
            .w_full()
            .on_action(move |_: &SelectNext, _, cx| next(cx))
            .on_action(move |_: &SelectPrev, _, cx| prev(cx))
            .on_action(move |_: &SelectFirst, _, cx| first(cx))
            .on_action(move |_: &SelectLast, _, cx| last(cx))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let Some(letter) = typed_letter(event) else {
                    return;
                };
                let now = cx.background_executor().now();
                let reset = cx.theme().motion.delay.type_ahead;
                let found = typed.update(cx, |s, cx| {
                    cx.notify();
                    s.type_ahead(letter, now, reset)
                });
                if found.is_some() {
                    cx.stop_propagation();
                }
            })
            .on_click(move |event: &ClickEvent, window, cx| {
                // A row's own click chooses it; Enter and Space on the list choose its current.
                if matches!(event, ClickEvent::Keyboard(_)) {
                    pick(&state, on_pick.as_ref(), window, cx);
                }
            })
            .child(rows)
    }
}

/// A list box state for a preview or a test, kept by `key` across frames.
pub(crate) fn keyed_state(
    key: &'static str,
    options: impl FnOnce() -> Vec<ListOption>,
    chosen: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ListBoxState> {
    window.use_keyed_state(key, cx, move |_, cx| {
        let options = options();
        ListBoxState::new(options, chosen, cx)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::Disableable as _;
    use gpui::AppContext as _;

    #[gpui::test]
    fn the_current_row_stops_at_the_ends_and_disabled_options_are_not_chosen(
        cx: &mut gpui::TestAppContext,
    ) {
        let state = cx.new(|cx| {
            let options = vec![
                super::super::option("Newest first"),
                super::super::option("Oldest first").disabled(true),
                super::super::option("Most replies"),
            ];
            ListBoxState::new(options, Some(2), cx)
        });
        state.update(cx, |s, _| {
            assert_eq!(s.current(), 2, "starts on the chosen option");
            assert_eq!(s.step(Step::Next), 2, "no wrapping");
            assert_eq!(s.step(Step::Prev), 1, "a disabled option is reachable");
            assert_eq!(s.pick_current(), None, "and can't be chosen");
            assert_eq!(s.chosen(), Some(2));
            assert_eq!(s.step(Step::First), 0);
            assert_eq!(s.pick_current(), Some(0));
            s.set_options(vec![super::super::option("Only")]);
            assert_eq!((s.current(), s.chosen()), (0, Some(0)));
        });
    }
}
