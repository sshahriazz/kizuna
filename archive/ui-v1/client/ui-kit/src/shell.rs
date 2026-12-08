//! The app shell's panes (§5, §5.1): how wide the sidebar and right panel
//! are, whether they sit beside the main pane, over it, or not at all, and
//! the splitters that resize them by pointer and by keyboard.
//!
//! [`PaneSizes`] is what the person chose (saved between runs);
//! [`arrange`] turns it and the window's width into what shows, keeping the
//! main pane at least [`layout::MAIN_MIN`] wide:
//!
//! - **Wide:** sidebar and right panel push the main pane. When all three
//!   don't fit, the right panel, then the sidebar, give up width down to
//!   their minimum; past that the right panel overlays the main pane.
//! - **Medium:** the sidebar pushes; the right panel overlays.
//! - **Compact:** the sidebar is hidden behind the rail and opens over the
//!   main pane; the right panel opens full width.
//!
//! A [`splitter`] is a focusable separator (the WAI-ARIA window splitter): ←
//! and → move it by [`STEP`], Home and End to the pane's narrowest and
//! widest, Enter collapses a collapsible pane and brings it back. Dragging
//! it below half the minimum collapses the pane; a double click restores
//! the default width.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, CursorStyle, DispatchPhase, ElementId, FocusHandle, InteractiveElement,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, actions, canvas, div,
    prelude::*, px,
};
use serde::{Deserialize, Serialize};

use crate::focus::ROVING_ROW;
use crate::responsive::SizeClass;
use crate::shortcuts::Shortcut;
use crate::theme::ActiveTheme;
use crate::tokens::layout;
use crate::{SelectFirst, SelectLast, SelectNext, SelectPrev};

actions!(
    shell,
    [
        /// Show or hide the sidebar.
        ToggleSidebar,
        /// Show or hide the right panel.
        ToggleRightPanel
    ]
);

/// Sidebar width range (§5).
pub const SIDEBAR_MIN: f32 = 220.0;
pub const SIDEBAR_MAX: f32 = 360.0;
/// Right panel width range (§5).
pub const PANEL_MIN: f32 = 320.0;
pub const PANEL_MAX: f32 = 520.0;
/// A splitter's line (it takes this much from the main pane).
pub const LINE: f32 = 1.0;
/// One arrow press on a splitter.
pub const STEP: f32 = 8.0;
/// Width of a splitter's grab area (the line itself is 1 px).
const GRAB: f32 = 8.0;

/// The shell's own shortcuts.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const VIEW: &str = "Layout";
    vec![
        Shortcut::new::<ToggleSidebar>(
            "shell.toggle-sidebar",
            "Show or hide the sidebar",
            VIEW,
            "secondary-shift-d",
            None,
        ),
        Shortcut::new::<ToggleRightPanel>(
            "shell.toggle-right-panel",
            "Show or hide the right panel",
            VIEW,
            "secondary-.",
            None,
        ),
    ]
}

/// What the person chose; saved between runs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSizes {
    pub sidebar: f32,
    pub right: f32,
    pub sidebar_collapsed: bool,
    pub right_open: bool,
}

impl Default for PaneSizes {
    fn default() -> Self {
        Self {
            sidebar: layout::SIDEBAR,
            right: layout::PANEL,
            sidebar_collapsed: false,
            right_open: false,
        }
    }
}

fn clamp_or(value: f32, min: f32, max: f32, default: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default
    }
}

impl PaneSizes {
    /// Widths inside their ranges (a saved file may be from another build,
    /// or edited by hand).
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            sidebar: clamp_or(self.sidebar, SIDEBAR_MIN, SIDEBAR_MAX, layout::SIDEBAR),
            right: clamp_or(self.right, PANEL_MIN, PANEL_MAX, layout::PANEL),
            ..self
        }
    }
}

/// Where a pane is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    /// Beside the main pane, this wide.
    Docked(f32),
    /// Over the main pane, this wide.
    Overlay(f32),
    Hidden,
}

impl Placement {
    #[must_use]
    pub fn is_shown(self) -> bool {
        self != Self::Hidden
    }

    /// Width it takes from the main pane.
    #[must_use]
    pub fn docked_width(self) -> f32 {
        match self {
            Self::Docked(w) => w,
            _ => 0.0,
        }
    }
}

/// What shows, for one window width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrangement {
    pub sidebar: Placement,
    pub right: Placement,
    /// Whether the sidebar's splitter shows (also while it is collapsed, so
    /// it can be dragged or Entered back out).
    pub sidebar_splitter: bool,
}

/// What shows in a window `width` wide of class `class`. `sidebar_peek`:
/// a compact window's sidebar has been opened over the main pane.
#[must_use]
pub fn arrange(sizes: PaneSizes, width: f32, class: SizeClass, sidebar_peek: bool) -> Arrangement {
    let sizes = sizes.sanitized();
    let beside_rail = (width - layout::RAIL).max(0.0);
    match class {
        SizeClass::Compact => Arrangement {
            sidebar: if sidebar_peek {
                Placement::Overlay(sizes.sidebar.min(beside_rail))
            } else {
                Placement::Hidden
            },
            right: if sizes.right_open {
                Placement::Overlay(width)
            } else {
                Placement::Hidden
            },
            sidebar_splitter: false,
        },
        SizeClass::Medium | SizeClass::Wide => {
            let collapsed = sizes.sidebar_collapsed;
            let wanted = if collapsed { 0.0 } else { sizes.sidebar };
            // The sidebar gives up width (to its minimum) when the main pane
            // would be narrower than it should.
            let shrink = |sidebar: f32, spare: f32| -> (f32, f32) {
                if spare >= 0.0 || collapsed {
                    return (sidebar, spare);
                }
                let give = (sidebar - SIDEBAR_MIN).max(0.0).min(-spare);
                (sidebar - give, spare + give)
            };
            // Wide: the right panel docks if, giving up width itself first
            // and then the sidebar's, the main pane keeps its minimum.
            let docked = (sizes.right_open && class == SizeClass::Wide)
                .then(|| {
                    let mut right = sizes.right;
                    let spare = beside_rail - 2.0 * LINE - wanted - right - layout::MAIN_MIN;
                    let give = if spare < 0.0 {
                        (right - PANEL_MIN).min(-spare)
                    } else {
                        0.0
                    };
                    right -= give;
                    let (sidebar, spare) = shrink(wanted, spare + give);
                    (spare >= 0.0).then_some((sidebar, right))
                })
                .flatten();
            let (sidebar, right) = match docked {
                Some((sidebar, right)) => (sidebar, Placement::Docked(right)),
                None => {
                    let spare = beside_rail - LINE - wanted - layout::MAIN_MIN;
                    let right = if sizes.right_open {
                        Placement::Overlay(sizes.right.min(beside_rail))
                    } else {
                        Placement::Hidden
                    };
                    (shrink(wanted, spare).0, right)
                }
            };
            Arrangement {
                sidebar: if collapsed {
                    Placement::Hidden
                } else {
                    Placement::Docked(sidebar)
                },
                right,
                sidebar_splitter: true,
            }
        }
    }
}

// ── panes opening and closing ───────────────────────────────────────────────

/// How settled counts as settled: a thousandth of the way.
const SETTLED: f32 = 0.001;

/// A pane opening and closing (§7 "spring-gentle": panels, sidebar
/// collapse): how far open it is, from 0.0 (shut) to 1.0 (open), and where it
/// was last shown, so it is drawn while it closes too.
///
/// Only showing and hiding moves: the pane's width comes from its
/// [`Placement`] each frame, so dragging a splitter or resizing the window
/// follows at once, and a pane that moves from beside the main pane to over
/// it (the window got narrower) stays open. A docked pane is drawn
/// `openness × width` wide; one over the main pane slides in by its width.
/// Under reduce motion it snaps.
#[derive(Debug, Clone)]
pub struct PaneMotion {
    state: gpui::SpringState,
    shown: Placement,
    /// When the spring last moved; `None` while it rests.
    last: Option<std::time::Instant>,
}

impl PaneMotion {
    /// At rest: open if `placement` shows, shut if not (no animation when
    /// the window first appears).
    #[must_use]
    pub fn new(placement: Placement) -> Self {
        Self {
            state: gpui::SpringState {
                position: if placement.is_shown() { 1.0 } else { 0.0 },
                velocity: 0.0,
            },
            shown: placement,
            last: None,
        }
    }

    /// How far open, 0.0 to 1.0.
    #[must_use]
    pub fn openness(&self) -> f32 {
        self.state.position.clamp(0.0, 1.0)
    }

    /// Moves the pane on to now, towards `placement`, asking for another
    /// frame while it moves. `None`: shut, draw nothing; otherwise where to
    /// draw the pane and how far open it is.
    pub fn frame(
        &mut self,
        placement: Placement,
        window: &mut Window,
        cx: &App,
    ) -> Option<(Placement, f32)> {
        let target = if placement.is_shown() { 1.0 } else { 0.0 };
        if placement.is_shown() {
            self.shown = placement;
        }
        let resting = gpui::SpringState {
            position: target,
            velocity: 0.0,
        };
        if cx.reduce_motion() {
            self.state = resting;
            self.last = None;
        } else if self.state != resting {
            let now = cx.background_executor().now();
            // The first step of a move takes no time: the pane starts where
            // it rests, however long it rested.
            let dt = self
                .last
                .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32());
            let spring = crate::motion::SPRING_GENTLE;
            self.state = spring.step(self.state, target, dt);
            if spring.is_settled(self.state, target, SETTLED) {
                self.state = resting;
                self.last = None;
            } else {
                self.last = Some(now);
                window.request_animation_frame();
            }
        }
        let open = self.openness();
        (open > 0.0).then_some((self.shown, open))
    }
}

// ── splitter ────────────────────────────────────────────────────────────────

/// Which side of its pane a splitter is on: dragging towards the pane
/// narrows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// On the pane's right edge (the sidebar's): → widens.
    Right,
    /// On the pane's left edge (the right panel's): ← widens.
    Left,
}

/// A width change from a splitter: `None` collapses the pane.
pub type OnResize = Rc<dyn Fn(Option<f32>, &mut Window, &mut App)>;

#[derive(Clone, Copy)]
struct Drag {
    pointer_x: Pixels,
    width: f32,
}

#[derive(Default)]
struct SplitterState {
    drag: Rc<Cell<Option<Drag>>>,
}

/// A splitter between a pane and the main pane. Build with [`splitter`].
#[derive(IntoElement)]
pub struct Splitter {
    id: ElementId,
    label: SharedString,
    focus: FocusHandle,
    edge: Edge,
    /// Current width, `None` while collapsed.
    width: Option<f32>,
    /// Width to come back to after collapsing.
    restore: f32,
    min: f32,
    max: f32,
    default: f32,
    collapsible: bool,
    on_resize: OnResize,
}

/// A splitter named `label` ("Sidebar width") for a pane now `width` wide
/// (`None`: collapsed), between `min` and `max`.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "one call site per pane; all required"
)]
pub fn splitter(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    edge: Edge,
    width: Option<f32>,
    restore: f32,
    (min, max, default): (f32, f32, f32),
    on_resize: impl Fn(Option<f32>, &mut Window, &mut App) + 'static,
) -> Splitter {
    Splitter {
        id: id.into(),
        label: label.into(),
        focus: focus.clone(),
        edge,
        width,
        restore,
        min,
        max,
        default,
        collapsible: false,
        on_resize: Rc::new(on_resize),
    }
}

impl Splitter {
    /// Enter, or a drag below half the minimum, collapses the pane.
    #[must_use]
    pub fn collapsible(mut self) -> Self {
        self.collapsible = true;
        self
    }
}

/// The width a drag of `dx` px from `start` asks for (`None`: collapse).
#[must_use]
pub fn dragged(
    start: f32,
    dx: f32,
    edge: Edge,
    (min, max): (f32, f32),
    collapsible: bool,
) -> Option<f32> {
    let wanted = match edge {
        Edge::Right => start + dx,
        Edge::Left => start - dx,
    };
    if collapsible && wanted < min / 2.0 {
        None
    } else {
        Some(wanted.clamp(min, max))
    }
}

impl RenderOnce for Splitter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors;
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
            on_resize,
        } = self;
        let focused = focus.is_focused(window);
        let dragging = drag.get().is_some();
        // ← → move the line itself, so their effect on the width depends on
        // which side of the pane it is.
        let towards = move |grow: bool| -> f32 {
            match (edge, grow) {
                (Edge::Right, true) | (Edge::Left, false) => STEP,
                _ => -STEP,
            }
        };
        let nudge = {
            let on_resize = on_resize.clone();
            move |right: bool, window: &mut Window, cx: &mut App| {
                let from = width.unwrap_or(0.0);
                let delta = towards(right);
                let next = if width.is_none() {
                    // Collapsed: any widening brings it back at its minimum.
                    (delta > 0.0).then_some(min)
                } else {
                    Some((from + delta).clamp(min, max))
                };
                if next.is_some() && next != width {
                    on_resize(next, window, cx);
                }
            }
        };
        let (left, right) = (nudge.clone(), nudge);
        let first = on_resize.clone();
        let last = on_resize.clone();
        let click = on_resize.clone();
        let line = if focused || dragging {
            c.focus_ring
        } else {
            c.border_subtle
        };

        crate::focus::name_with(&focus, || format!("splitter:{label}"), cx);
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector.clone())
            .key_context(ROVING_ROW)
            .track_focus(&focus)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_orientation(gpui::Orientation::Vertical)
            .aria_numeric_value(f64::from(width.unwrap_or(0.0).round()))
            .aria_min_numeric_value(f64::from(if collapsible { 0.0 } else { min }))
            .aria_max_numeric_value(f64::from(max))
            .flex_none()
            .relative()
            .h_full()
            .w(px(LINE))
            .bg(line)
            .on_action(move |_: &SelectPrev, window, cx| left(false, window, cx))
            .on_action(move |_: &SelectNext, window, cx| right(true, window, cx))
            // Home / End: the pane's narrowest and widest, whichever side.
            .on_action(move |_: &SelectFirst, window, cx| {
                first(
                    Some(if edge == Edge::Right { min } else { max }),
                    window,
                    cx,
                );
            })
            .on_action(move |_: &SelectLast, window, cx| {
                last(
                    Some(if edge == Edge::Right { max } else { min }),
                    window,
                    cx,
                );
            })
            .on_click(move |event: &ClickEvent, window, cx| match event {
                ClickEvent::Keyboard(_) if collapsible => {
                    click(
                        if width.is_some() { None } else { Some(restore) },
                        window,
                        cx,
                    );
                }
                ClickEvent::Mouse(m) if m.up.click_count == 2 => {
                    click(Some(default), window, cx);
                }
                _ => {}
            })
            .child(
                // The grab area: wider than the line, centred on it.
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-GRAB / 2.0))
                    .w(px(GRAB))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .hover(move |s| s.bg(c.border_strong.opacity(0.5)))
                    .when(focused || dragging, |d| d.bg(c.focus_ring.opacity(0.35)))
                    .on_mouse_down(MouseButton::Left, {
                        let drag = drag.clone();
                        move |e, window, _| {
                            drag.set(Some(Drag {
                                pointer_x: e.position.x,
                                width: width.unwrap_or(0.0),
                            }));
                            window.refresh();
                        }
                    }),
            )
            .child(
                // Follows the pointer anywhere in the window while dragging.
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
                                let dx = f32::from(e.position.x - d.pointer_x);
                                let next = dragged(d.width, dx, edge, (min, max), collapsible);
                                if next != width {
                                    on_resize(next, window, cx);
                                }
                                cx.stop_propagation();
                            }
                        });
                        window.on_mouse_event({
                            let drag = drag.clone();
                            move |_: &MouseUpEvent, phase, window, _| {
                                if phase == DispatchPhase::Capture && drag.take().is_some() {
                                    window.refresh();
                                }
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(sidebar: f32, right: f32, open: bool) -> PaneSizes {
        PaneSizes {
            sidebar,
            right,
            sidebar_collapsed: false,
            right_open: open,
        }
    }

    #[test]
    fn wide_windows_push_the_main_pane_and_keep_it_readable() {
        let s = sizes(264.0, 360.0, true);
        // Plenty of room: everything as chosen.
        let a = arrange(s, 1400.0, SizeClass::Wide, false);
        assert_eq!(a.sidebar, Placement::Docked(264.0));
        assert_eq!(a.right, Placement::Docked(360.0));
        // Tighter: the right panel gives up width first…
        let a = arrange(s, 1150.0, SizeClass::Wide, false);
        assert_eq!(a.sidebar, Placement::Docked(264.0));
        let main = 1150.0 - 64.0 - 2.0 * LINE - 264.0 - a.right.docked_width();
        assert!((main - 480.0).abs() < 0.01, "main pane {main}");
        // …then the sidebar, down to its minimum…
        let a = arrange(s, 1100.0, SizeClass::Wide, false);
        assert_eq!(a.right, Placement::Docked(PANEL_MIN));
        assert_eq!(
            a.sidebar,
            Placement::Docked(1100.0 - 64.0 - 2.0 * LINE - PANEL_MIN - 480.0)
        );
        // …and past that the panel overlays instead, sizes untouched.
        let a = arrange(s, 1000.0, SizeClass::Wide, false);
        assert_eq!(a.sidebar, Placement::Docked(264.0));
        assert_eq!(a.right, Placement::Overlay(360.0));
        // The widest sidebar in the narrowest wide window still leaves 480.
        let a = arrange(
            sizes(SIDEBAR_MAX, 360.0, false),
            900.0,
            SizeClass::Wide,
            false,
        );
        assert_eq!(a.sidebar, Placement::Docked(900.0 - 64.0 - LINE - 480.0));
        // Closed: hidden.
        let a = arrange(sizes(300.0, 400.0, false), 1400.0, SizeClass::Wide, false);
        assert_eq!(a.right, Placement::Hidden);
        assert_eq!(a.sidebar, Placement::Docked(300.0));
    }

    #[test]
    fn medium_windows_overlay_the_panel_and_compact_ones_hide_the_sidebar() {
        let s = sizes(264.0, 360.0, true);
        let a = arrange(s, 900.0, SizeClass::Medium, false);
        assert_eq!(a.sidebar, Placement::Docked(264.0));
        assert_eq!(a.right, Placement::Overlay(360.0));
        // Narrower: the sidebar gives up width for the main pane, down to
        // its minimum (then the main pane takes what is left).
        let a = arrange(s, 800.0, SizeClass::Medium, false);
        assert_eq!(a.sidebar, Placement::Docked(800.0 - 64.0 - LINE - 480.0));
        let a = arrange(s, 700.0, SizeClass::Medium, false);
        assert_eq!(a.sidebar, Placement::Docked(SIDEBAR_MIN));
        assert!(a.sidebar_splitter);

        let a = arrange(s, 500.0, SizeClass::Compact, false);
        assert_eq!(a.sidebar, Placement::Hidden);
        assert_eq!(a.right, Placement::Overlay(500.0), "full width");
        assert!(!a.sidebar_splitter);
        let a = arrange(sizes(264.0, 360.0, false), 300.0, SizeClass::Compact, true);
        assert_eq!(
            a.sidebar,
            Placement::Overlay(300.0 - 64.0),
            "fits beside the rail"
        );
    }

    #[test]
    fn a_collapsed_sidebar_keeps_its_splitter_and_its_width() {
        let s = PaneSizes {
            sidebar_collapsed: true,
            ..sizes(300.0, 360.0, false)
        };
        let a = arrange(s, 1200.0, SizeClass::Wide, false);
        assert_eq!(a.sidebar, Placement::Hidden);
        assert!(a.sidebar_splitter);
        assert_eq!(s.sanitized().sidebar, 300.0, "remembered for later");
    }

    #[test]
    fn saved_sizes_are_kept_in_range() {
        let s = PaneSizes {
            sidebar: 9_000.0,
            right: f32::NAN,
            ..PaneSizes::default()
        }
        .sanitized();
        assert_eq!(s.sidebar, SIDEBAR_MAX);
        assert_eq!(s.right, layout::PANEL);
        let parsed: PaneSizes = serde_json::from_str(r#"{"sidebar": 100}"#).expect("partial");
        assert_eq!(parsed.sanitized().sidebar, SIDEBAR_MIN);
        assert_eq!(parsed.right, layout::PANEL, "missing fields default");
    }

    #[test]
    fn dragging_follows_the_edge_and_snaps_shut_below_half_the_minimum() {
        let range = (SIDEBAR_MIN, SIDEBAR_MAX);
        assert_eq!(dragged(264.0, 20.0, Edge::Right, range, true), Some(284.0));
        assert_eq!(
            dragged(264.0, 500.0, Edge::Right, range, true),
            Some(SIDEBAR_MAX)
        );
        assert_eq!(
            dragged(264.0, -60.0, Edge::Right, range, true),
            Some(SIDEBAR_MIN)
        );
        assert_eq!(dragged(264.0, -200.0, Edge::Right, range, true), None);
        assert_eq!(
            dragged(264.0, -200.0, Edge::Right, range, false),
            Some(SIDEBAR_MIN)
        );
        // The right panel's splitter is on its left edge.
        let range = (PANEL_MIN, PANEL_MAX);
        assert_eq!(dragged(360.0, -40.0, Edge::Left, range, false), Some(400.0));
        // From collapsed, dragging out reopens it.
        assert_eq!(
            dragged(0.0, 150.0, Edge::Right, (220.0, 360.0), true),
            Some(220.0)
        );
    }
}
