//! Keeps the control with focus in sight (docs/04 §9.9, §11.2): Tab into a part of a dialog's
//! body that has scrolled away, and the body scrolls just enough to show it, with its label and
//! what goes with it (a hint, a picker's results).
//!
//! The controls and the scroller don't know each other. A control that has focus marks where it
//! is ([`mark`]: every pressable and field does, through the press core); what must be seen with
//! it marks more (a form field, [`together`]; the people picker, all of itself); and the
//! scroller around it ([`Sight::around`]) takes the marks as it is placed. It moves when focus
//! came to another control, or when what shows with that control, or its own room, grew or
//! shrank: never otherwise, so the wheel isn't fought. A control the pointer pressed stays
//! where it is, or the press would be lost; and a body whose own [`super::IntoView`] just
//! moved it isn't moved twice.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, ScrollHandle, Styled as _, Window, canvas,
};

use super::into_view::least;
use crate::ActiveTheme as _;

/// Where the control with focus is, and all that is seen with it.
#[derive(Clone, Copy, PartialEq)]
struct Marked {
    control: Bounds<Pixels>,
    whole: Bounds<Pixels>,
}

impl Marked {
    /// What to show in `room`: the whole, if the control is in what fits of it from its top.
    fn shown(&self, room: Pixels) -> Bounds<Pixels> {
        if self.control.bottom() - self.whole.top() <= room {
            self.whole
        } else {
            self.control
        }
    }
}

/// A scroller being placed: what is marked in it, and whether something in it moved it.
#[derive(Default)]
struct Placing {
    marked: Option<Marked>,
    moved: bool,
}

/// The scrollers being placed now, the innermost last.
#[derive(Default)]
struct Marks(Vec<Placing>);

impl gpui::Global for Marks {}

impl Marks {
    fn inner(cx: &mut App) -> Option<Marked> {
        cx.default_global::<Self>().0.last().and_then(|p| p.marked)
    }

    /// `at` has focus, or is seen with what has.
    fn add(at: Bounds<Pixels>, cx: &mut App) {
        if let Some(Placing { marked, .. }) = cx.default_global::<Self>().0.last_mut() {
            *marked = Some(match *marked {
                Some(m) => Marked {
                    whole: m.whole.union(&at),
                    ..m
                },
                None => Marked {
                    control: at,
                    whole: at,
                },
            });
        }
    }
}

/// The scroller being placed was moved by what is in it: what is marked in it is where it was,
/// and says nothing until it is placed again.
pub(super) fn moved(cx: &mut App) {
    if let Some(placing) = cx.default_global::<Marks>().0.last_mut() {
        placing.moved = true;
    }
}

/// What `focus`'s control takes up, if it has focus: put this in it (or in something larger
/// that must be seen with it) as a child. It draws nothing.
#[must_use]
pub(crate) fn mark(focus: &FocusHandle, window: &Window) -> Option<AnyElement> {
    focus.is_focused(window).then(|| {
        canvas(|at, _, cx| Marks::add(at, cx), |_, (), _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element()
    })
}

/// `el`, all of it seen with whichever control in it has focus.
pub(crate) fn together(el: impl IntoElement) -> InSight {
    InSight {
        child: el.into_any_element(),
        follows: None,
    }
}

/// The control last scrolled to, how tall what is seen with it was, and the room there was.
type Last = Rc<RefCell<Option<(FocusHandle, Pixels, Pixels)>>>;

/// A scroller that follows focus. Keep it in the view that draws the scroller.
#[derive(Clone, Default)]
pub(crate) struct Sight {
    last: Last,
}

impl Sight {
    /// `scroller` (which `track_scroll`s `scroll`), following focus.
    pub(crate) fn around(&self, scroll: &ScrollHandle, scroller: impl IntoElement) -> InSight {
        InSight {
            child: scroller.into_any_element(),
            follows: Some((scroll.clone(), Rc::clone(&self.last))),
        }
    }
}

/// [`Sight::around`] a scroller, or [`together`].
pub(crate) struct InSight {
    child: AnyElement,
    follows: Option<(ScrollHandle, Last)>,
}

/// Whether the pointer, at `at`, is on the part of `control` that shows in `view`.
fn pointed(control: Bounds<Pixels>, view: Bounds<Pixels>, at: Point<Pixels>) -> bool {
    control.contains(&at) && view.contains(&at)
}

/// Scrolls `scroll` to `marked` if focus came to it (by the keyboard, or from elsewhere), or
/// it or its room changed its height.
fn follow(
    scroll: &ScrollHandle,
    last: &Last,
    marked: Option<Marked>,
    window: &mut Window,
    cx: &mut App,
) {
    let focused = window.focused(cx);
    let mut last = last.borrow_mut();
    let (Some(marked), Some(focused)) = (marked, focused.clone()) else {
        // Focus is elsewhere: coming back shows its control again.
        if last
            .as_ref()
            .is_some_and(|(f, ..)| Some(f) != focused.as_ref())
        {
            *last = None;
        }
        return;
    };
    let view = scroll.bounds();
    let (whole, room) = (marked.whole.size.height, view.size.height);
    // At a display scaling of 125 % and the like, a height measures a hair more or less as the
    // body moves.
    let hair = cx.theme().line.divider / 2.0;
    let same = |a: Pixels, b: Pixels| (a - b).abs() < hair;
    let came = last.as_ref().is_none_or(|(f, ..)| *f != focused);
    if !came
        && last
            .as_ref()
            .is_some_and(|(_, w, r)| same(*w, whole) && same(*r, room))
    {
        return;
    }
    *last = Some((focused, whole, room));
    // Focus comes as the mouse goes down: a control moved from under it would lose the click.
    if came
        && !window.last_input_was_keyboard()
        && pointed(marked.control, view, window.mouse_position())
    {
        return;
    }
    let at = marked.shown(view.size.height);
    let by = least(view.top(), view.bottom(), at.top(), at.bottom());
    let mut offset = scroll.offset();
    let to = (offset.y + by).clamp(-scroll.max_offset().y, Pixels::ZERO);
    if to != offset.y {
        offset.y = to;
        scroll.set_offset(offset);
        // Placed already this frame: it shows moved in the next.
        window.defer(cx, |window, _| window.refresh());
    }
}

impl Element for InSight {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((scroll, last)) = &self.follows {
            cx.default_global::<Marks>().0.push(Placing::default());
            self.child.prepaint(window, cx);
            let placed = cx.default_global::<Marks>().0.pop().unwrap_or_default();
            // Moved in this frame: the next, already asked for, places it again.
            if !placed.moved {
                follow(scroll, last, placed.marked, window, cx);
            }
        } else {
            let before = Marks::inner(cx);
            self.child.prepaint(window, cx);
            if Marks::inner(cx) != before {
                Marks::add(bounds, cx);
            }
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    #[test]
    fn what_goes_with_a_control_shows_from_its_top_unless_that_hides_the_control() {
        let at = |top: f32, height: f32| Bounds {
            origin: point(px(0.0), px(top)),
            size: size(px(100.0), px(height)),
        };
        let marked = Marked {
            control: at(20.0, 40.0),
            whole: at(0.0, 300.0),
        };
        assert!(marked.shown(px(400.0)) == marked.whole, "it all fits");
        assert!(marked.shown(px(100.0)) == marked.whole, "its top fits");
        assert!(marked.shown(px(50.0)) == marked.control);
    }

    #[test]
    fn a_press_beside_the_body_is_not_on_a_control_hidden_there() {
        let at = |top: f32, height: f32| Bounds {
            origin: point(px(0.0), px(top)),
            size: size(px(100.0), px(height)),
        };
        let (view, control) = (at(100.0, 200.0), at(280.0, 60.0));
        let on = |y: f32| pointed(control, view, point(px(50.0), px(y)));
        assert!(on(290.0), "the part that shows");
        assert!(!on(320.0), "under the buttons");
        assert!(!on(200.0), "elsewhere in the body");
    }
}
