//! The splitter between a pane and the main pane (docs/04 §5 "Splitters", §9.5, §11): a
//! `line-divider` line in `border-subtle` with a `splitter_grab` grab area and the resize
//! cursor; `border-strong` on hover; `focus-ring` while focused or dragged. A state change
//! never changes its width. While its pane opens or closes, the pane draws its moving edge and
//! the splitter's resting line steps aside ([`Splitter::line`]).
//!
//! It is a focusable separator with its value (the WAI-ARIA window splitter): ← and → move the
//! line by `splitter_key_step`, Home and End take the pane to its narrowest and widest, Enter
//! collapses a collapsible pane and brings it back at its old width. Dragging follows the
//! pointer with no animation (§7.3 row 4); dragging a collapsible pane below
//! `splitter_collapse_fraction` of its minimum collapses it; a double click restores the
//! default width. Dragging is never the only way (WCAG 2.5.7).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, DispatchPhase, ElementId, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, Orientation,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
};

use crate::focus::{self, ROVING_ROW};
use crate::registry::{self, Component, Scope};
use crate::tokens::Layout;
use crate::{ActiveTheme as _, SelectFirst, SelectLast, SelectNext, SelectPrev};

/// The group the grab area names, so the line answers its hover.
const GRAB: &str = "kit-splitter-grab";

/// Which side of its pane a splitter is on: dragging toward the pane narrows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// On the pane's right edge (the sidebar's): → widens.
    Right,
    /// On the pane's left edge (the right panel's): ← widens.
    Left,
}

/// A width from a splitter: `None` collapses the pane.
pub type OnResize = Rc<dyn Fn(Option<Pixels>, &mut Window, &mut App)>;

/// The width a drag of `dx` from `start` asks for, within `(min, max)`; `None` collapses
/// (only below `collapse_below`, for a collapsible pane).
#[must_use]
pub fn dragged(
    start: Pixels,
    dx: Pixels,
    edge: Edge,
    (min, max): (Pixels, Pixels),
    collapse_below: Option<Pixels>,
) -> Option<Pixels> {
    let wanted = match edge {
        Edge::Right => start + dx,
        Edge::Left => start - dx,
    };
    match collapse_below {
        Some(below) if wanted < below => None,
        _ => Some(wanted.clamp(min, max)),
    }
}

/// The width ← (`right` false) or → (`right` true) asks for, by `step`, within `(min, max)`:
/// a collapsed pane comes back at its minimum when widened. `None`: nothing changes.
#[must_use]
pub fn nudged(
    width: Option<Pixels>,
    right: bool,
    edge: Edge,
    step: Pixels,
    (min, max): (Pixels, Pixels),
) -> Option<Pixels> {
    // The arrows move the line itself, so which one widens depends on the pane's side.
    let grow = match edge {
        Edge::Right => right,
        Edge::Left => !right,
    };
    let next = match width {
        None if grow => min,
        None => return None,
        Some(w) if grow => (w + step).clamp(min, max),
        Some(w) => (w - step).clamp(min, max),
    };
    (Some(next) != width).then_some(next)
}

#[derive(Clone, Copy)]
struct Drag {
    pointer_x: Pixels,
    width: Pixels,
}

#[derive(Default)]
struct SplitterState {
    drag: Rc<Cell<Option<Drag>>>,
}

/// A splitter between a pane and the main pane. Build it with [`splitter`].
#[derive(IntoElement)]
pub struct Splitter {
    id: ElementId,
    label: SharedString,
    focus: FocusHandle,
    edge: Edge,
    /// The width now; `None` while collapsed.
    width: Option<Pixels>,
    /// The width to come back to after collapsing.
    restore: Option<Pixels>,
    min: Pixels,
    max: Pixels,
    default: Pixels,
    collapsible: bool,
    /// Whether it draws its line at rest (focused or dragged, it always does).
    line: bool,
    on_resize: OnResize,
}

/// A splitter named `label` ("Sidebar width") for a pane now `width` wide (`None`:
/// collapsed), between `min` and `max` (by default `layout-sidebar`'s range: see
/// [`Splitter::panel`]). `on_resize` gets each new width; the caller stores it.
#[must_use]
pub fn splitter(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    edge: Edge,
    width: Option<Pixels>,
    layout: &Layout,
    on_resize: impl Fn(Option<Pixels>, &mut Window, &mut App) + 'static,
) -> Splitter {
    Splitter {
        id: id.into(),
        label: label.into(),
        focus: focus.clone(),
        edge,
        width,
        restore: None,
        min: layout.sidebar_min,
        max: layout.sidebar_max,
        default: layout.sidebar,
        collapsible: false,
        line: true,
        on_resize: Rc::new(on_resize),
    }
}

impl Splitter {
    /// The right panel's range and default (`layout-panel`) instead of the sidebar's.
    #[must_use]
    pub fn panel(mut self, layout: &Layout) -> Self {
        (self.min, self.max, self.default) = (layout.panel_min, layout.panel_max, layout.panel);
        self
    }

    /// Whether it draws its resting line: not while its pane opens or closes, when the pane
    /// draws its moving edge in that place (`Pane::settled`). Focused or dragged, the line
    /// shows in `focus-ring` either way.
    #[must_use]
    pub const fn line(mut self, shown: bool) -> Self {
        self.line = shown;
        self
    }

    /// Enter, or a drag below `splitter_collapse_fraction` of the minimum, collapses the
    /// pane; Enter again brings it back at `restore` (its width before).
    #[must_use]
    pub fn collapsible(mut self, restore: Pixels) -> Self {
        self.collapsible = true;
        self.restore = Some(restore);
        self
    }
}

impl RenderOnce for Splitter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, layout) = (&theme.colors, &theme.layout);
        let drag = window
            .use_keyed_state(self.id.clone(), cx, |_, _| SplitterState::default())
            .read(cx)
            .drag
            .clone();
        let Self {
            id,
            label,
            focus,
            edge,
            width,
            restore,
            min,
            max,
            default,
            collapsible,
            line: line_shown,
            on_resize,
        } = self;
        let step = layout.splitter_key_step;
        let collapse_below = collapsible.then(|| min * layout.splitter_collapse_fraction);
        // Its line shows focus as every ring does (`focus::rings_shown`), and while dragged.
        let active = (focus.is_focused(window) && crate::focus::rings_shown(window, cx))
            || drag.get().is_some();
        let nudge = {
            let on_resize = on_resize.clone();
            move |right: bool, window: &mut Window, cx: &mut App| {
                if let Some(next) = nudged(width, right, edge, step, (min, max)) {
                    on_resize(Some(next), window, cx);
                }
            }
        };
        let (left, right) = (nudge.clone(), nudge);
        let (first, last, click) = (on_resize.clone(), on_resize.clone(), on_resize.clone());
        // Home and End: the pane's narrowest and widest, whichever side it is on.
        let (home, end) = match edge {
            Edge::Right => (min, max),
            Edge::Left => (max, min),
        };
        let line = theme.line.divider;
        let inset = (layout.splitter_grab - line) / 2.0;

        focus::name_with(&focus, || format!("splitter:{label}"), cx);
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector)
            .key_context(ROVING_ROW)
            .track_focus(&focus)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_orientation(Orientation::Vertical)
            .aria_numeric_value(f64::from(width.unwrap_or_default().round().as_f32()))
            .aria_numeric_value_step(f64::from(step.as_f32()))
            .aria_min_numeric_value(f64::from(if collapsible { 0.0 } else { min.as_f32() }))
            .aria_max_numeric_value(f64::from(max.as_f32()))
            .flex_none()
            .relative()
            .h_full()
            .w(line)
            .on_action(move |_: &SelectPrev, window, cx| left(false, window, cx))
            .on_action(move |_: &SelectNext, window, cx| right(true, window, cx))
            .on_action(move |_: &SelectFirst, window, cx| first(Some(home), window, cx))
            .on_action(move |_: &SelectLast, window, cx| last(Some(end), window, cx))
            .on_click(move |event: &ClickEvent, window, cx| match event {
                ClickEvent::Keyboard(_) if collapsible => {
                    let back = restore.unwrap_or(default);
                    click(width.is_none().then_some(back), window, cx);
                }
                ClickEvent::Mouse(m) if m.up.click_count == 2 => click(Some(default), window, cx),
                _ => {}
            })
            .child(
                // The grab area: wider than the line, centred on it; the line inside it.
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(-inset)
                    .w(layout.splitter_grab)
                    .group(GRAB)
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(MouseButton::Left, {
                        let drag = drag.clone();
                        move |e, window, cx| {
                            drag.set(Some(Drag {
                                pointer_x: e.position.x,
                                width: width.unwrap_or_default(),
                            }));
                            cx.stop_propagation();
                            window.refresh();
                        }
                    })
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(inset)
                            .w(line)
                            .when(active, |d| d.bg(c.focus_ring))
                            .when(!active && line_shown, |d| {
                                let strong = c.border_strong;
                                d.bg(c.border_subtle)
                                    .group_hover(GRAB, move |s| s.bg(strong))
                            }),
                    ),
            )
            .child(follow_pointer(
                drag,
                edge,
                width,
                (min, max),
                collapse_below,
                on_resize,
            ))
    }
}

/// While a drag is on, follows the pointer anywhere in the window until the button comes up.
fn follow_pointer(
    drag: Rc<Cell<Option<Drag>>>,
    edge: Edge,
    width: Option<Pixels>,
    range: (Pixels, Pixels),
    collapse_below: Option<Pixels>,
    on_resize: OnResize,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            if drag.get().is_none() {
                return;
            }
            window.on_mouse_event({
                let (drag, on_resize) = (drag.clone(), on_resize.clone());
                move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let Some(d) = drag.get() else { return };
                    if e.pressed_button != Some(MouseButton::Left) {
                        drag.set(None);
                        window.refresh();
                        return;
                    }
                    let dx = e.position.x - d.pointer_x;
                    let next = dragged(d.width, dx, edge, range, collapse_below);
                    if next != width {
                        on_resize(next, window, cx);
                    }
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && drag.take().is_some() {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

impl Component for Splitter {
    const NAME: &'static str = "Splitter";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "The focusable line between the sidebar or the right panel \
        and the main pane: drag it, or use ← → Home End, and Enter to collapse the sidebar.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let focus = window
            .use_keyed_state("splitter-preview-focus", cx, |_, cx| {
                [
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                ]
            })
            .read(cx)
            .clone();
        let width = window.use_keyed_state("splitter-preview-width", cx, |_, _| None::<Pixels>);
        let theme = Arc::clone(cx.theme());
        let l = &theme.layout;
        let sidebar = (*width.read(cx)).unwrap_or(l.sidebar);
        let pane = |w: Pixels| div().flex_none().h_full().w(w).bg(theme.colors.bg_sidebar);
        let resize = {
            let width = width.clone();
            move |w: Option<Pixels>, _: &mut Window, cx: &mut App| {
                width.update(cx, |state, cx| {
                    *state = w;
                    cx.notify();
                });
            }
        };
        div()
            .flex()
            .w_full()
            .h(theme.size.attachment_max)
            .bg(theme.colors.bg_app)
            .child(pane(sidebar))
            .child(splitter(
                "preview-sidebar-splitter",
                "Sidebar width",
                &focus[0],
                Edge::Right,
                Some(sidebar),
                l,
                resize,
            ))
            .child(div().flex_1())
            .child(
                splitter(
                    "preview-collapsed-splitter",
                    "Collapsed sidebar width",
                    &focus[1],
                    Edge::Right,
                    None,
                    l,
                    |_, _, _| {},
                )
                .collapsible(l.sidebar),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn dragging_follows_the_edge_and_snaps_shut_below_the_fraction() {
        let range = (px(220.0), px(360.0));
        let below = Some(px(110.0));
        let drag =
            |start: f32, dx: f32, edge, below| dragged(px(start), px(dx), edge, range, below);
        assert_eq!(drag(264.0, 20.0, Edge::Right, below), Some(px(284.0)));
        assert_eq!(drag(264.0, 500.0, Edge::Right, below), Some(px(360.0)));
        assert_eq!(drag(264.0, -60.0, Edge::Right, below), Some(px(220.0)));
        assert_eq!(drag(264.0, -200.0, Edge::Right, below), None);
        assert_eq!(drag(264.0, -200.0, Edge::Right, None), Some(px(220.0)));
        // The right panel's splitter is on its left edge.
        let panel = (px(320.0), px(520.0));
        assert_eq!(
            dragged(px(360.0), px(-40.0), Edge::Left, panel, None),
            Some(px(400.0))
        );
        // From collapsed, dragging out reopens it.
        assert_eq!(drag(0.0, 150.0, Edge::Right, below), Some(px(220.0)));
    }

    #[test]
    fn arrows_move_the_line_and_bring_a_collapsed_pane_back_at_its_minimum() {
        let range = (px(220.0), px(360.0));
        let step = px(8.0);
        let nudge = |w: Option<f32>, right, edge| nudged(w.map(px), right, edge, step, range);
        assert_eq!(nudge(Some(264.0), true, Edge::Right), Some(px(272.0)));
        assert_eq!(nudge(Some(264.0), false, Edge::Right), Some(px(256.0)));
        assert_eq!(
            nudge(Some(264.0), false, Edge::Left),
            Some(px(272.0)),
            "← widens"
        );
        assert_eq!(
            nudge(Some(360.0), true, Edge::Right),
            None,
            "already widest"
        );
        assert_eq!(nudge(Some(356.0), true, Edge::Right), Some(px(360.0)));
        assert_eq!(nudge(None, true, Edge::Right), Some(px(220.0)));
        assert_eq!(nudge(None, false, Edge::Right), None);
    }
}
