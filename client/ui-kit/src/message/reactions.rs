//! A message's reactions bar (docs/04 §9.6 "Reactions bar and reaction chip", §11.3): a
//! toolbar named "Reactions" of the kit's reaction chips in a wrapping row, `space-1-5` apart,
//! the add chip last. One Tab stop: ← → (Home, End) move between its chips (roving focus,
//! §11.2), and a disabled chip stays reachable so it can be read (the add chip at 20 reactions,
//! saying why).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};

use crate::ActiveTheme as _;
use crate::chip::ReactionChip;
use crate::focus::{Axis, keyed, keyed_keys};
use crate::overlay::TriggerBounds;
use crate::traits::Clickable as _;

/// The add chip's own: where it was drawn, so the picker opens by it, and what it does then.
pub type OnPick = Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>;

/// The reactions bar. Build it with [`reactions_bar`]; add its chips with
/// [`ReactionsBar::chip`] and the add chip with [`ReactionsBar::add`].
#[derive(IntoElement)]
pub struct ReactionsBar {
    id: ElementId,
    label: SharedString,
    chips: Vec<(SharedString, ReactionChip)>,
    add: Option<(ReactionChip, Option<OnPick>)>,
    enter: bool,
}

/// A toolbar named `label` ("Reactions"), with element `id`.
#[must_use]
pub fn reactions_bar(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ReactionsBar {
    ReactionsBar {
        id: id.into(),
        label: label.into(),
        chips: Vec::new(),
        add: None,
        enter: false,
    }
}

impl ReactionsBar {
    /// A reaction chip, known to the keyboard's type-ahead as `name` ("party popper").
    #[must_use]
    pub fn chip(mut self, name: impl Into<SharedString>, chip: ReactionChip) -> Self {
        self.chips.push((name.into(), chip));
        self
    }

    /// Focus goes into the bar (its active chip) as it draws: → on its message (§11.2).
    #[must_use]
    pub const fn enter(mut self, enter: bool) -> Self {
        self.enter = enter;
        self
    }

    /// The add chip, last; `on_pick` (none while it is disabled) opens the picker by where the
    /// chip was drawn.
    #[must_use]
    pub fn add(mut self, chip: ReactionChip, on_pick: Option<OnPick>) -> Self {
        self.add = Some((chip, on_pick));
        self
    }
}

impl RenderOnce for ReactionsBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let mut labels: Vec<SharedString> = self.chips.iter().map(|(n, _)| n.clone()).collect();
        if self.add.is_some() {
            labels.push(SharedString::new_static("Add reaction"));
        }
        let (list, bounds) = window.with_id(self.id.clone(), |window| {
            let list = keyed(&self.id, labels, false, window, cx);
            let bounds = self.add.as_ref().map(|_| {
                window
                    .use_keyed_state("add-at", cx, |_, _| TriggerBounds::new())
                    .read(cx)
                    .clone()
            });
            (list, bounds)
        });
        if self.enter {
            let list = list.clone();
            window.defer(cx, move |window, cx| {
                list.update(cx, |list, cx| list.focus_active(window, cx));
            });
        }
        let handles: Vec<_> = {
            let list = list.read(cx);
            (0..list.len()).map(|i| list.handle(i)).collect()
        };
        let mut handles = handles.into_iter();
        let mut chips: Vec<AnyElement> = Vec::with_capacity(self.chips.len() + 1);
        for (_, chip) in self.chips {
            let chip = match handles.next() {
                Some(handle) => chip.focusable(&handle).reachable_when_disabled(),
                None => chip,
            };
            chips.push(chip.into_any_element());
        }
        if let Some((chip, on_pick)) = self.add {
            let chip = match handles.next() {
                Some(handle) => chip.focusable(&handle).reachable_when_disabled(),
                None => chip,
            };
            let chip = match (on_pick, &bounds) {
                (Some(pick), Some(bounds)) => {
                    let at = bounds.clone();
                    chip.on_click(move |_, window, cx| pick(at.get(), window, cx))
                }
                _ => chip,
            };
            let tracked = div()
                .relative()
                .child(chip)
                .children(bounds.map(|b| b.track()));
            chips.push(tracked.into_any_element());
        }
        let bar = div()
            .id(self.id)
            .role(Role::Toolbar)
            .aria_label(self.label)
            .mt(theme.space.s1_5)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space.s1_5);
        keyed_keys(bar, Axis::Horizontal, &list).children(chips)
    }
}
