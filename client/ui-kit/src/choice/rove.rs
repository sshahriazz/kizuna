//! A set of options as one Tab stop (docs/04 §11.2, WAI-ARIA radio group and tabs): Tab enters
//! at the chosen option (the first if none is), the arrows move focus and choose as they go,
//! wrapping, Home and End jump to the ends, and Tab leaves at once. A disabled option is
//! reached so it can be read, but isn't chosen (§10.3). Radio groups also find an option by
//! the letter typed (`delay-type-ahead`).
//!
//! The roving list lives beside the control, kept by its id ([`rove`]), like the toolbar's.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Div, ElementId, Entity, FocusHandle, InteractiveElement as _, KeyDownEvent, SharedString,
    Stateful, Window,
};

use super::OnChoose;
use crate::focus::{Axis, RovingList, Step, typed_letter};
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};

/// A set's roving focus.
pub(super) struct Rove {
    list: RovingList,
}

/// The roving list of the set with element `id` and options `labels`: kept while they stay the
/// same, made afresh when they change. While focus is outside the set, its Tab stop is the
/// chosen option.
pub(super) fn rove(
    id: &ElementId,
    labels: Vec<SharedString>,
    chosen: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Rove> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("roving"));
    let fresh = labels.clone();
    let state = window.use_keyed_state(key, cx, move |_, cx| Rove {
        list: RovingList::new(fresh, true, cx),
    });
    if state.read(cx).list.labels() != labels.as_slice() {
        state.update(cx, |rove, cx| rove.list = RovingList::new(labels, true, cx));
    }
    state.update(cx, |rove, _| {
        if rove.list.focused(window).is_some() {
            rove.list.sync(window);
        } else if let Some(chosen) = chosen {
            rove.list.select(chosen);
        }
    });
    state
}

/// Each option's focus handle, in order (only the active one is a Tab stop).
pub(super) fn handles(rove: &Entity<Rove>, cx: &App) -> Vec<FocusHandle> {
    let list = &rove.read(cx).list;
    (0..list.len()).map(|i| list.handle(i)).collect()
}

/// What choosing option `index` does: `on_choose` for an option that can be chosen and isn't
/// already, nothing otherwise.
pub(super) fn chooser(
    on_choose: Option<OnChoose>,
    enabled: Rc<[bool]>,
    chosen: Option<usize>,
) -> OnChoose {
    Rc::new(move |index, window, cx| {
        let can = enabled.get(index).copied().unwrap_or(false);
        if let Some(choose) = on_choose.as_ref().filter(|_| can && chosen != Some(index)) {
            choose(index, window, cx);
        }
    })
}

/// `el`, the set's container, moving through `rove` on the arrows of `axis` and choosing what
/// it lands on; with `type_ahead`, typing a letter jumps to an option starting with it.
pub(super) fn keys(
    el: Stateful<Div>,
    axis: Axis,
    rove: &Entity<Rove>,
    choose: &OnChoose,
    type_ahead: bool,
) -> Stateful<Div> {
    let step = |step: Step| {
        let (rove, choose) = (rove.clone(), Rc::clone(choose));
        move |window: &mut Window, cx: &mut App| {
            let index = rove.update(cx, |rove, cx| rove.list.go(step, window, cx));
            choose(index, window, cx);
        }
    };
    let (next, prev) = (step(Step::Next), step(Step::Prev));
    let (first, last) = (step(Step::First), step(Step::Last));
    let el = el
        .key_context(axis.key_context())
        .on_action(move |_: &SelectNext, window, cx| next(window, cx))
        .on_action(move |_: &SelectPrev, window, cx| prev(window, cx))
        .on_action(move |_: &SelectFirst, window, cx| first(window, cx))
        .on_action(move |_: &SelectLast, window, cx| last(window, cx));
    if !type_ahead {
        return el;
    }
    let (rove, choose) = (rove.clone(), Rc::clone(choose));
    el.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let Some(typed) = typed_letter(event) else {
            return;
        };
        let found = rove.update(cx, |rove, cx| rove.list.type_ahead(typed, window, cx));
        if let Some(index) = found {
            choose(index, window, cx);
            cx.stop_propagation();
        }
    })
}
