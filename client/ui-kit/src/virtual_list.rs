//! Virtual list (§9 Message list, §11): a list of any length that lays out
//! only the rows on screen (plus a little either side).
//!
//! Built for the message list, so the newest row is at the bottom:
//!
//! - **Anchored.** At the bottom it stays there as rows arrive. Scrolled up,
//!   it stays put, and the rows that arrive meanwhile are counted on a
//!   "N new messages" pill that jumps back down.
//! - **Lazy history.** Only part of the whole set is loaded. When the reader
//!   comes within [`LOAD_AHEAD`] rows of the oldest one, the list emits
//!   [`VirtualListEvent::NeedOlder`]; the owner loads a page and calls
//!   [`VirtualList::prepend`]. What is on screen does not move.
//! - **Screen readers** get each row's position in the *whole* set ("message
//!   3,412 of 100,000") although only the rows on screen exist in the tree.
//! - **Keyboard.** The list is one tab stop. ↑ ↓ move between rows, Page
//!   Up / Page Down by a screenful, Home / End to the oldest loaded and the
//!   newest. The active row is the list's active descendant, so a screen
//!   reader reads it as focused, and it scrolls into view only when it isn't.
//!
//! The owner draws a row from its position in the whole set (0 = oldest),
//! and gives the label screen readers hear for it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    AnimationExt, AnyElement, App, Bounds, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ListAlignment, ListOffset, ListState, ParentElement, Pixels,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    prelude::*, px,
};

use crate::button::{ButtonStyle, button};
use crate::focus::ROVING;
use crate::icon::{self, Icon};
use crate::motion;
use crate::scroll;
use crate::theme::ActiveTheme;
use crate::tokens::{radius, space};
use crate::{SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev};

/// Within this many rows of the oldest loaded one, ask for older history.
pub const LOAD_AHEAD: usize = 40;
/// Height laid out above and below the viewport, so a quick scroll never
/// shows a gap.
const OVERDRAW: f32 = 800.0;

/// One drawn row.
pub struct Row {
    /// What a screen reader hears for the row ("Mei Chen, 10:42, Hello").
    pub label: SharedString,
    pub element: AnyElement,
    /// Space above the row that is not part of it (between groups of
    /// messages): outside its hover fill and its focus ring.
    pub space_before: f32,
}

/// Draws the row at a position in the whole set (0 = oldest).
pub type RenderRow = dyn Fn(usize, &mut Window, &mut App) -> Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualListEvent {
    /// The reader is near the oldest loaded row and there is older history:
    /// load some and [`VirtualList::prepend`] it. Sent once until then.
    NeedOlder,
}

pub struct VirtualList {
    label: SharedString,
    state: ListState,
    focus: FocusHandle,
    jump: FocusHandle,
    /// Position in the whole set of the first loaded row.
    first: usize,
    /// Rows in the whole set, loaded or not.
    total: usize,
    /// The keyboard's place (a loaded index).
    active: Option<usize>,
    /// Rows that arrived while the reader was scrolled up.
    unseen: usize,
    /// `NeedOlder` went out and nothing has been prepended since.
    waiting: bool,
    /// Where each row was drawn in the last frame (loaded index → bounds).
    drawn: Rc<RefCell<BTreeMap<usize, Bounds<Pixels>>>>,
    /// Rows that came in at the bottom, by position: when (they fade in).
    arriving: BTreeMap<usize, std::time::Instant>,
    render_row: Rc<RenderRow>,
}

impl EventEmitter<VirtualListEvent> for VirtualList {}

impl Focusable for VirtualList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VirtualList {
    /// A list named `label` of `total` rows, of which the newest `loaded` are
    /// loaded, showing the newest.
    pub fn new(
        label: impl Into<SharedString>,
        total: usize,
        loaded: usize,
        render_row: impl Fn(usize, &mut Window, &mut App) -> Row + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let loaded = loaded.min(total);
        let focus = cx.focus_handle().tab_stop(true);
        Self {
            label: label.into(),
            state: ListState::new(loaded, ListAlignment::Bottom, px(OVERDRAW)),
            focus,
            jump: cx.focus_handle().tab_stop(true),
            first: total - loaded,
            total,
            active: None,
            unseen: 0,
            waiting: false,
            drawn: Rc::default(),
            arriving: BTreeMap::new(),
            render_row: Rc::new(render_row),
        }
    }

    /// The "N new messages" pill's focus (while it shows).
    #[must_use]
    pub fn jump_focus(&self) -> &FocusHandle {
        &self.jump
    }

    /// Rows in the whole set.
    #[must_use]
    pub fn total(&self) -> usize {
        self.total
    }

    /// Position in the whole set of the oldest loaded row.
    #[must_use]
    pub fn first_loaded(&self) -> usize {
        self.first
    }

    /// How many rows are loaded.
    #[must_use]
    pub fn loaded(&self) -> usize {
        self.state.item_count()
    }

    /// The active row's position in the whole set.
    #[must_use]
    pub fn active(&self) -> Option<usize> {
        self.active.map(|ix| self.first + ix)
    }

    /// Rows that arrived while scrolled up (the pill's count).
    #[must_use]
    pub fn unseen(&self) -> usize {
        self.unseen
    }

    /// Whether the newest row is in view and new ones will stay in view.
    #[must_use]
    pub fn is_at_bottom(&self) -> bool {
        self.state.logical_scroll_top().item_ix >= self.state.item_count()
    }

    /// Loads `count` older rows above the oldest one. The rows on screen stay
    /// exactly where they are. After a failed load, `prepend(0)` lets the
    /// list ask again.
    pub fn prepend(&mut self, count: usize, cx: &mut Context<Self>) {
        let count = count.min(self.first);
        self.waiting = false;
        if count == 0 {
            return;
        }
        self.state.splice(0..0, count);
        self.first -= count;
        self.active = self.active.map(|a| a + count);
        // The rows drawn so far keep their place under their new indices.
        let mut drawn = self.drawn.borrow_mut();
        *drawn = std::mem::take(&mut *drawn)
            .into_iter()
            .map(|(ix, bounds)| (ix + count, bounds))
            .collect();
        drop(drawn);
        cx.notify();
    }

    /// Adds `count` new rows at the bottom. At the bottom they come into
    /// view; scrolled up they are counted as unseen.
    pub fn push(&mut self, count: usize, cx: &mut Context<Self>) {
        if count == 0 {
            return;
        }
        let at_bottom = self.is_at_bottom();
        let len = self.state.item_count();
        self.state.splice(len..len, count);
        self.total += count;
        if !at_bottom {
            self.unseen += count;
        }
        cx.notify();
    }

    /// Adds `count` rows that just came in (someone else's messages): as
    /// [`Self::push`], and at the bottom they fade in and rise 4 px
    /// (§7.3: `duration-fast`, `ease-enter`). Your own sends use `push`:
    /// they appear at once.
    pub fn arrive(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.is_at_bottom() && !cx.reduce_motion() {
            let now = cx.background_executor().now();
            for position in self.total..self.total + count {
                self.arriving.insert(position, now);
            }
        }
        self.push(count, cx);
    }

    /// Back to the newest row (the pill).
    pub fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        self.state.scroll_to_end();
        self.unseen = 0;
        cx.notify();
    }

    /// Makes the row at `position` (in the whole set) active and brings it
    /// into view. Ignored if it isn't loaded.
    pub fn select(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(ix) = position.checked_sub(self.first) {
            self.go(ix, cx);
        }
    }

    /// Where the active row was drawn in the last frame (window
    /// coordinates), to open its menu there.
    #[must_use]
    pub fn active_bounds(&self) -> Option<Bounds<Pixels>> {
        let ix = self.active?;
        self.drawn.borrow().get(&ix).copied()
    }

    /// The row at `position` changed height (a reaction, an edit): lays it
    /// out again. Nothing on screen moves.
    pub fn remeasure(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(ix) = position.checked_sub(self.first)
            && ix < self.state.item_count()
        {
            self.state.remeasure_items(ix..ix + 1);
            cx.notify();
        }
    }

    /// Whether the reader has scrolled away from the newest rows (more than
    /// the last one is out of view), so "Jump to present" shows.
    #[must_use]
    pub fn is_away(&self) -> bool {
        let len = self.state.item_count();
        len > 0 && !self.is_at_bottom() && !self.drawn.borrow().contains_key(&(len - 1))
    }

    /// Positions (in the whole set) of the rows on screen in the last frame,
    /// oldest first: what the reader can see (read receipts, "jump to
    /// unread").
    #[must_use]
    pub fn rows_on_screen(&self) -> Vec<usize> {
        self.on_screen()
            .into_iter()
            .map(|ix| self.first + ix)
            .collect()
    }

    /// The loaded rows wholly on screen in the last frame, oldest first (or
    /// those partly on screen, if a single row is taller than the list).
    fn on_screen(&self) -> Vec<usize> {
        let view = self.state.viewport_bounds();
        let drawn = self.drawn.borrow();
        let whole: Vec<usize> = drawn
            .iter()
            .filter(|(_, b)| {
                b.top() >= view.top() - px(0.5) && b.bottom() <= view.bottom() + px(0.5)
            })
            .map(|(ix, _)| *ix)
            .collect();
        if !whole.is_empty() {
            return whole;
        }
        drawn
            .iter()
            .filter(|(_, b)| b.bottom() > view.top() && b.top() < view.bottom())
            .map(|(ix, _)| *ix)
            .collect()
    }

    /// The newest row on screen (the last loaded one at the bottom).
    fn newest_on_screen(&self) -> Option<usize> {
        let len = self.state.item_count();
        if len == 0 {
            return None;
        }
        self.on_screen()
            .last()
            .copied()
            .or(Some(if self.is_at_bottom() {
                len - 1
            } else {
                self.state.logical_scroll_top().item_ix.min(len - 1)
            }))
    }

    /// Moves the active row by `delta` (no active row yet: the newest on
    /// screen becomes active, without moving).
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.state.item_count();
        if len == 0 {
            return;
        }
        let Some(from) = self.active else {
            let ix = self.newest_on_screen().unwrap_or(len - 1);
            self.go(ix, cx);
            return;
        };
        let to = from.saturating_add_signed(delta).min(len - 1);
        self.go(to, cx);
    }

    /// A screenful: the rows wholly on screen, less one kept for context.
    fn page(&self) -> isize {
        let rows = self.on_screen().len().saturating_sub(1).max(1);
        isize::try_from(rows).unwrap_or(1)
    }

    fn go(&mut self, ix: usize, cx: &mut Context<Self>) {
        let len = self.state.item_count();
        if len == 0 {
            return;
        }
        let ix = ix.min(len - 1);
        self.active = Some(ix);
        self.reveal(ix);
        cx.notify();
    }

    /// Scrolls just enough to show row `ix` whole; nothing moves if it
    /// already shows.
    fn reveal(&mut self, ix: usize) {
        if ix + 1 == self.state.item_count() {
            // The newest row: back to the bottom, which follows new rows.
            self.state.scroll_to_end();
            self.unseen = 0;
            return;
        }
        let view = self.state.viewport_bounds();
        let drawn = self.drawn.borrow();
        let top = || ListOffset {
            item_ix: ix,
            offset_in_item: px(0.0),
        };
        match drawn.get(&ix) {
            Some(b) if b.top() >= view.top() - px(0.5) && b.bottom() <= view.bottom() + px(0.5) => {
            }
            Some(b) if b.top() < view.top() || b.size.height > view.size.height => {
                self.state.scroll_to(top());
            }
            Some(b) => self.state.scroll_by(b.bottom() - view.bottom()),
            // Off screen (a page jump): above goes to the top edge, below to
            // the bottom edge.
            None if drawn.keys().next().is_none_or(|first| ix < *first) => {
                self.state.scroll_to(top());
            }
            None => self.state.scroll_to_reveal_item(ix),
        }
    }

    /// Asks for older history when the oldest rows come near.
    fn check_older(&mut self, cx: &mut Context<Self>) {
        if self.first == 0 || self.waiting {
            return;
        }
        let oldest_shown = self
            .drawn
            .borrow()
            .keys()
            .next()
            .copied()
            .unwrap_or_else(|| self.state.logical_scroll_top().item_ix);
        if oldest_shown < LOAD_AHEAD {
            self.waiting = true;
            cx.emit(VirtualListEvent::NeedOlder);
        }
    }
}

impl Render for VirtualList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        if self.is_at_bottom() {
            self.unseen = 0;
        }
        self.check_older(cx);
        let label = self.label.clone();
        crate::focus::name_with(&self.focus, || format!("list:{label}"), cx);
        let focused = self.focus.is_focused(window);
        // The ring is for the keyboard only (§10), like every focus ring.
        let ringed = focused && window.last_input_was_keyboard();
        let ring = theme.shadow(crate::tokens::Elevation::FocusRing);
        // Arriving (Tab, F6, a click): the newest row on screen is active.
        if focused && self.active.is_none() {
            self.active = self.newest_on_screen();
        }
        // Decided on the last frame's rows, before they are forgotten.
        let away = self.is_away();
        self.drawn.borrow_mut().clear();

        let (first, total) = (self.first, self.total);
        let active = self.active;
        // A row near the oldest loaded one drawn this frame asks for older
        // history once the frame is done (keys and the bar move the view
        // after render).
        let wants_older = self.first > 0 && !self.waiting;
        let render_row = self.render_row.clone();
        let drawn = self.drawn.clone();
        let this = cx.entity().downgrade();
        // Arrivals still fading in, as 0 to 1.
        let now = cx.background_executor().now();
        self.arriving
            .retain(|_, since| now.saturating_duration_since(*since) < motion::FAST);
        let arriving: Rc<BTreeMap<usize, f32>> = Rc::new(
            self.arriving
                .iter()
                .map(|(&position, since)| {
                    let t = now.saturating_duration_since(*since).as_secs_f32()
                        / motion::FAST.as_secs_f32();
                    (position, motion::EASE_ENTER.at(t))
                })
                .collect(),
        );
        if !arriving.is_empty() {
            window.request_animation_frame();
        }
        let rows = gpui::list(self.state.clone(), move |ix, window, cx| {
            let position = first + ix;
            let Row {
                label,
                element,
                space_before,
            } = render_row(position, window, cx);
            let arrive = arriving.get(&position).copied();
            let is_active = active == Some(ix);
            let drawn = drawn.clone();
            let near_top = this.clone();
            let this = this.clone();
            let ring = ring.clone();
            let row = div()
                .id(("row", position))
                .debug_selector(move || format!("row-{position}"))
                .role(Role::ListItem)
                .aria_label(label)
                .aria_position_in_set(position + 1)
                .aria_size_of_set(total)
                .when(is_active, |d| d.aria_active_descendant())
                .relative()
                // A gutter: `space-2` on the left, the scrollbar's track on
                // the right, so the hover fill and the ring never run under
                // the scrollbar or against the pane's edge.
                .ml(px(space::S2))
                .mr(px(scroll::TRACK))
                .rounded(px(radius::MD))
                .when(is_active && focused, |d| d.bg(c.bg_hover))
                .when_some(arrive, |d, t| d.opacity(t).top(px(4.0 * (1.0 - t))));
            // Hover eases like every pressable surface's (§10).
            let row = crate::press::eased(("row", position).into(), window, cx)
                .apply(row, c.bg_hover, c.bg_hover, None, None)
                // The keyboard's place: `ring-focus` drawn inside the row,
                // under its children, so the message toolbar floats over it
                // and nothing shifts.
                .when(is_active && ringed, |d| d.shadow(ring))
                .on_click(move |_, _, cx| {
                    this.update(cx, |list, cx| {
                        list.active = Some(ix);
                        cx.notify();
                    })
                    .ok();
                })
                .child(element)
                // Records where the row landed (for the keyboard and paging).
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            drawn.borrow_mut().insert(ix, bounds);
                            if wants_older && ix < LOAD_AHEAD {
                                cx.defer(move |cx| {
                                    near_top.update(cx, |list, cx| list.check_older(cx)).ok();
                                });
                            }
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );
            // Space between groups sits above the row, outside its fill
            // and its ring.
            div().pt(px(space_before)).child(row).into_any_element()
        })
        .size_full();

        // Rows arrived while scrolled up: "N new messages"; just far up:
        // "Jump to present". Either goes back to the newest.
        let pill = (self.unseen > 0 || away).then(|| {
            let text = match self.unseen {
                0 => "Jump to present".to_owned(),
                1 => "1 new message".to_owned(),
                n => format!("{n} new messages"),
            };
            let jump = button(
                "jump-to-latest",
                text,
                ButtonStyle::Primary,
                &self.jump,
                &theme,
            )
            .compact()
            .gap(px(space::S1))
            .rounded_full()
            .child(icon::icon(Icon::ArrowDown, c.text_on_accent))
            .on_click(cx.listener(|this, _, window, cx| {
                this.jump_to_latest(cx);
                window.focus(&this.focus, cx);
            }));
            div()
                .debug_selector(|| "jump-to-latest".into())
                .absolute()
                .bottom(px(space::S4))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(jump)
                .with_animation(
                    "jump-to-latest-enter",
                    motion::spring_curve(motion::SPRING_GENTLE),
                    |d, t| {
                        d.opacity(t.min(1.0))
                            .bottom(px(space::S4 - 8.0 * (1.0 - t)))
                    },
                )
        });

        // Once the rows are placed: if "away" changed with this frame's
        // scroll, draw again so the pill follows.
        let away_check = {
            let state = self.state.clone();
            let drawn = self.drawn.clone();
            let this = cx.entity().downgrade();
            canvas(
                move |_, _, cx| {
                    let len = state.item_count();
                    let now = len > 0
                        && state.logical_scroll_top().item_ix < len
                        && !drawn.borrow().contains_key(&(len - 1));
                    if now != away {
                        cx.defer(move |cx| {
                            this.update(cx, |_, cx| cx.notify()).ok();
                        });
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_0()
        };

        div()
            .id("virtual-list")
            .key_context(ROVING)
            .track_focus(&self.focus)
            .role(Role::List)
            .aria_label(self.label.clone())
            .relative()
            .size_full()
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrev, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectPageDown, _, cx| {
                let page = this.page();
                this.step(page, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, _, cx| {
                let page = this.page();
                this.step(-page, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| this.go(0, cx)))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                let last = this.state.item_count().saturating_sub(1);
                this.go(last, cx);
            }))
            // The list took the wheel; the page around it stays still.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(rows)
            .child(away_check)
            .child(scroll::list_scrollbar(
                "virtual-list-scrollbar",
                &self.state,
            ))
            .children(pill)
    }
}
