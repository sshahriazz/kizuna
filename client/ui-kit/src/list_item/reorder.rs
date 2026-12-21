//! Reordering a list by dragging (docs/04 §9.4 *Reordering*, §7.3 rows 64–67, §10.3
//! *Dragging*): wrap each row in [`reorder`]. Picking a row up leaves a placeholder in its
//! place (`bg-control` in the row's shape, its content hidden) while the preview, the row's
//! name on `bg-overlay` with a `border-subtle` edge at `shadow-4`, follows the pointer (GPUI's
//! drag preview). The row under the pointer opens a gap a row high on the side the dragged row
//! would land, on `spring-snug` (row 65), and the gap closes the same way when the pointer
//! leaves or the drag is cancelled (row 67); dropping calls `on_move(from, to)`. The row the
//! owner marks [`Reorder::dropped`] once it stands in its new place shows the drop tint,
//! `accent-subtle`, settling back to its resting fill (row 66; not shown under reduce motion).
//! Esc or a drop outside the list leaves the order as it was. Dragging is never the only way:
//! the page also offers keys and Move up and Move down (WCAG 2.5.7).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, DragMoveEvent, ElementId, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::ActiveTheme as _;
use crate::list_item::list_item;
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Spring, Tint, TintKind};
use crate::registry::{Component, Scope, Status};
use crate::theme::Elevation;

/// What a row being dragged carries: its list and its place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dragged {
    /// The list it came from (a row only lands in its own list).
    pub list: SharedString,
    /// Its place when picked up.
    pub from: usize,
    label: SharedString,
}

/// The preview that follows the pointer: the row's name on the overlay surface (drawn by GPUI
/// while a row is dragged).
pub struct DragPreview {
    label: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Self::surface(self.label.clone(), cx)
    }
}

type Moved = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
type Picked = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A row that can be dragged to another place in its list.
#[derive(IntoElement)]
pub struct Reorder {
    id: ElementId,
    list: SharedString,
    index: usize,
    label: SharedString,
    child: AnyElement,
    lifted: bool,
    enabled: bool,
    dropped: bool,
    on_move: Option<Moved>,
    on_pick: Option<Picked>,
}

/// Row `index` of the list `list`, named `label` in the preview, drawn as `child`.
#[must_use]
pub fn reorder(
    id: impl Into<ElementId>,
    list: impl Into<SharedString>,
    index: usize,
    label: impl Into<SharedString>,
    child: impl IntoElement,
) -> Reorder {
    Reorder {
        id: id.into(),
        list: list.into(),
        index,
        label: label.into(),
        child: child.into_any_element(),
        lifted: false,
        enabled: true,
        dropped: false,
        on_move: None,
        on_pick: None,
    }
}

impl Reorder {
    /// This row is the one being dragged: a placeholder shows in its place.
    #[must_use]
    pub const fn lifted(mut self, lifted: bool) -> Self {
        self.lifted = lifted;
        self
    }

    /// Whether it may be picked up (a row the person can't move can't). Others may still
    /// land beside it only if it is enabled too.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// This row holds what was just dropped, now in its new place: the drop tint shows once
    /// and settles (row 66). Keep it set until the next pick; it plays again only after it
    /// was unset.
    #[must_use]
    pub const fn dropped(mut self, dropped: bool) -> Self {
        self.dropped = dropped;
        self
    }

    /// Called with the dragged row's place and this row's when one is dropped on it.
    #[must_use]
    pub fn on_move(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    /// Called with this row's place when it is picked up.
    #[must_use]
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }
}

/// Which side of a row the gap opens on: where the dragged row would land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// It comes from below: it lands before this row.
    Before,
    /// It comes from above: it lands after this row.
    After,
}

/// A row's motion, kept beside it by its id: the gap (0 shut … 1 a row high), which side it
/// opens on, whether a dragged row is over it now, and the drop tint.
struct RowMotion {
    gap: Spring,
    side: Cell<Side>,
    over: Cell<bool>,
    tint: Tint,
    /// It was marked dropped when last drawn (the tint plays on the change only).
    dropped: Cell<bool>,
}

fn row_motion(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<RowMotion> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("reorder"));
    window.use_keyed_state(key, cx, |_, _| RowMotion {
        gap: Spring::new(),
        side: Cell::new(Side::After),
        over: Cell::new(false),
        tint: Tint::new(),
        dropped: Cell::new(false),
    })
}

/// Where a dragged row `from` of `list` would land beside row `index` of `own`, if the
/// pointer at the event is over it: the side its gap opens on.
fn landing(d: &Dragged, own: &SharedString, index: usize, over: bool) -> Option<Side> {
    if !over || d.list != *own || d.from == index {
        return None;
    }
    Some(if d.from < index {
        Side::After
    } else {
        Side::Before
    })
}

impl RenderOnce for Reorder {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let row = theme.size.row_line;
        let (radius, slot) = (theme.radius.row, theme.colors.bg_control);
        let (list, index) = (self.list.clone(), self.index);
        let motion = row_motion(&self.id, window, cx);
        let view = window.current_view();
        // The drop tint plays when the row is first marked dropped.
        let tint = {
            let m = motion.read(cx);
            if self.dropped && !m.dropped.get() {
                m.tint.play();
            }
            m.dropped.set(self.dropped);
            m.tint.clone()
        };
        let strength = tint.sample(TintKind::Decor, window, cx);
        // The gap: open while a row of this list is dragged over this one.
        let (spring, side) = {
            let m = motion.read(cx);
            if !cx.has_active_drag() {
                m.over.set(false);
            }
            (m.gap.clone(), m.side.get())
        };
        let open = motion.read(cx).over.get() && self.enabled;
        let mut policy = choreography::sprung(&theme.motion, Sprung::ReorderGap);
        policy.epsilon /= row.as_f32().max(f32::EPSILON);
        let gap: f32 = spring.sample(if open { 1.0 } else { 0.0 }, &policy, window, cx);
        let gap = row * gap.max(0.0);
        let el = div()
            .id(self.id)
            .debug_selector(move || format!("reorder-{list}-{index}"))
            .rounded(radius)
            .when(strength > 0.0, |el| {
                let mut tinted = theme.colors.accent_subtle;
                tinted.a *= strength;
                el.bg(tinted)
            })
            .map(|el| match side {
                Side::Before => el.pt(gap),
                Side::After => el.pb(gap),
            });
        if !self.enabled {
            return el.child(self.child);
        }
        let list = self.list.clone();
        let value = Dragged {
            list: self.list.clone(),
            from: index,
            label: self.label,
        };
        let pick = self.on_pick;
        let el = el
            .on_drag(value, move |d, _, window, cx| {
                if let Some(pick) = &pick {
                    pick(d.from, window, cx);
                }
                let label = d.label.clone();
                cx.new(|_| DragPreview { label })
            })
            .on_drag_move::<Dragged>({
                let (list, motion) = (list.clone(), motion.downgrade());
                move |e: &DragMoveEvent<Dragged>, _, cx| {
                    let over = e.bounds.contains(&e.event.position);
                    let landing = landing(e.drag(cx), &list, index, over);
                    let Some(motion) = motion.upgrade() else {
                        return;
                    };
                    let m = motion.read(cx);
                    if let Some(side) = landing {
                        m.side.set(side);
                    }
                    if m.over.replace(landing.is_some()) != landing.is_some() {
                        cx.notify(view);
                    }
                }
            });
        let el = match self.on_move {
            Some(moved) => el.on_drop(move |d: &Dragged, window, cx| {
                if d.list == list && d.from != index {
                    moved(d.from, index, window, cx);
                }
            }),
            None => el,
        };
        el.when(self.lifted, |el| el.bg(slot))
            .child(div().when(self.lifted, |c| c.invisible()).child(self.child))
    }
}

impl Component for Reorder {
    const NAME: &'static str = "Reorder";
    const SCOPE: Scope = Scope::Rows;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A row dragged to another place in its list (docs/04 §9.4 \
        *Reordering*): a placeholder where it was, its name following the pointer, a gap where \
        it would land. Role hierarchy rows use it; Move up and Move down do the same without a \
        drag.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let (space, width) = (theme.space, theme.size.dialog_sm);
        let row = |i: usize, name: &'static str| {
            reorder(
                ("reorder-preview", i),
                "reorder-preview",
                i,
                name,
                list_item(("reorder-preview-row", i), name),
            )
        };
        div()
            .flex()
            .gap(space.s6)
            .child(
                div()
                    .w(width)
                    .child(row(0, "Admin"))
                    .child(row(1, "Moderator").lifted(true))
                    .child(row(2, "Member").enabled(false)),
            )
            .child(DragPreview::render_static("Moderator", cx))
            .into_any_element()
    }
}

impl DragPreview {
    /// The preview as it shows under the pointer, for the Gallery.
    fn render_static(label: &'static str, cx: &App) -> AnyElement {
        Self::surface(label.into(), cx).into_any_element()
    }

    fn surface(label: SharedString, cx: &App) -> gpui::Div {
        let theme = cx.theme();
        let (s, r, c) = (&theme.space, &theme.radius, &theme.colors);
        div()
            .bg(c.bg_overlay)
            .border(theme.line.edge)
            .border_color(c.border_subtle)
            .shadow(theme.elevation(Elevation::Modal).to_vec())
            .rounded(r.row)
            .px(s.s3)
            .py(s.s2)
            .text_color(c.text_primary)
            .child(label)
    }
}
