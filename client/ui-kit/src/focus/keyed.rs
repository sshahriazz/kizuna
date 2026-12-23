//! The roving list of a stateless element, kept beside it by its element id: a toolbar's tools, a
//! list box drawn by `RenderOnce`.

use std::sync::Arc;

use gpui::{App, ElementId, Entity, InteractiveElement, SharedString, Window};

use super::roving::{Axis, RovingList, Step};
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};

/// The roving list of a stateless element (a toolbar's tools, a list box drawn by
/// `RenderOnce`), kept beside it under its element `id` for items named `labels`. When they
/// change, items whose labels stay keep their handles ([`RovingList::set_labels`]), so focus
/// on them stays. Follows focus moved by a click. A view that draws many items (the
/// sidebar) keeps its own [`RovingList`] and uses [`super::roving`], so nothing is collected
/// each frame.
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
