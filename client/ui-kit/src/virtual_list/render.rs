//! Drawing the list: settling what the last frame decided, then GPUI's `list()` over the loaded
//! rows (each on its plate, sampled for its fade, recording where it landed), a check after
//! layout, and the scrollbar.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div,
};

use super::drawn::{Drawn, Frame};
use super::fades::{Fade, Fades};
use super::row::{Plate, slot};
use super::{LOAD_AHEAD, RenderRow, VirtualList};
use crate::motion::choreography;
use crate::{
    ActiveTheme as _, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp,
    SelectPrev, Theme, focus, scroll,
};

/// What every row of this frame shares.
struct Rows {
    first: usize,
    total: usize,
    len: usize,
    active: Option<usize>,
    focused: bool,
    ringed: bool,
    /// Near the oldest (newest) loaded row, ask for more once the frame is done.
    wants_older: bool,
    wants_newer: bool,
    render_row: Rc<RenderRow>,
    drawn: Rc<RefCell<Frame>>,
    fades: Fades,
    this: WeakEntity<VirtualList>,
}

impl Rows {
    fn row(&self, ix: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        let position = self.first + ix;
        let theme = Arc::clone(cx.theme());
        let arrival = choreography::arrival(&theme.motion).presence;
        let removal = choreography::row_item(&theme.motion).presence;
        let opacity = match self.fades.sample(position, &arrival, &removal, window, cx) {
            Fade::Shown => 1.0,
            Fade::Partly(opacity) => opacity,
            Fade::Gone => {
                // Its fade has ended: the gap closes in this frame, and it is taken out after.
                let this = self.this.clone();
                cx.defer(move |cx| {
                    this.update(cx, |list, cx| list.finish_leaving(position, cx))
                        .ok();
                });
                return div().into_any_element();
            }
        };
        let row = (self.render_row)(position, window, cx);
        let space = row.space_before;
        let current = self.active == Some(ix);
        let plate = Plate {
            position,
            total: self.total,
            active: current && self.focused,
            ringed: current && self.ringed,
            current,
            opacity,
        }
        .build(row, &theme);
        let this = self.this.clone();
        let plate = plate
            .on_click(move |_, _, cx| {
                this.update(cx, |list, cx| {
                    list.active = list.loaded_ix(position);
                    cx.notify();
                })
                .ok();
            })
            .child(self.record(ix, space, opacity));
        slot(space, plate)
    }

    /// Records where the row landed (for the keyboard, paging and the estimates), and near an
    /// end of what is loaded asks for more once the frame is done (keys and the bar move the
    /// view after render).
    fn record(&self, ix: usize, gap: gpui::Pixels, opacity: f32) -> impl IntoElement {
        let drawn = Rc::clone(&self.drawn);
        let near_end = (self.wants_older && ix < LOAD_AHEAD)
            || (self.wants_newer && ix + LOAD_AHEAD >= self.len);
        let this = self.this.clone();
        canvas(
            move |bounds, _, cx| {
                drawn.borrow_mut().record(
                    ix,
                    Drawn {
                        bounds,
                        gap,
                        opacity,
                    },
                );
                if near_end {
                    cx.defer(move |cx| {
                        this.update(cx, |list, cx| {
                            list.check_older(cx);
                            list.check_newer(cx);
                        })
                        .ok();
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl VirtualList {
    /// A deleted row's fade has ended: take it out (once).
    fn finish_leaving(&mut self, position: usize, cx: &mut Context<Self>) {
        if self.fades.is_leaving(position) {
            self.take_out(position, cx);
        }
    }

    /// Deleted rows that weren't drawn in the last frame (scrolled out mid-fade) are taken out
    /// at once: nothing off screen runs (§7.4). Newest first, so positions still to do don't
    /// move.
    fn settle_leaving(&mut self, cx: &mut Context<Self>) {
        for position in self.fades.leaving().into_iter().rev() {
            let drawn = self
                .loaded_ix(position)
                .is_some_and(|ix| self.drawn.borrow().contains(ix));
            if !drawn {
                self.take_out(position, cx);
            }
        }
    }

    /// After layout: if the reader moved away from (or back to) the newest rows with this
    /// frame's scroll, or rows wait for an estimate the rows just drawn can give, draw again.
    fn after_layout(&self, away: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let drawn = Rc::clone(&self.drawn);
        let this = cx.entity().downgrade();
        let (after, unhinted, hinted_width) = (self.after, self.unhinted, self.hinted_width);
        canvas(
            move |_, _, cx| {
                let len = state.item_count();
                let now_away = after > 0
                    || (len > 0
                        && state.logical_scroll_top().item_ix < len
                        && !drawn.borrow().contains(len - 1));
                let width_changed = hinted_width != Some(state.viewport_bounds().size.width);
                let can_hint = drawn.borrow().estimate().is_some();
                if now_away != away || ((unhinted || width_changed) && can_hint) {
                    cx.defer(move |cx| {
                        this.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_0()
    }

    fn rows(&self, focused: bool, ringed: bool, cx: &mut Context<Self>) -> Rows {
        Rows {
            first: self.first,
            total: self.total,
            len: self.state.item_count(),
            active: self.active,
            focused,
            ringed,
            wants_older: self.first > 0 && !self.waiting,
            wants_newer: self.after > 0 && !self.waiting_newer,
            render_row: Rc::clone(&self.render_row),
            drawn: Rc::clone(&self.drawn),
            fades: self.fades.clone(),
            this: cx.entity().downgrade(),
        }
    }
}

impl Render for VirtualList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Settled on the last frame's rows, before they are forgotten.
        self.settle_leaving(cx);
        self.hint();
        self.step_glide(window, cx);
        if self.is_at_bottom() {
            self.unseen = 0;
        }
        self.check_older(cx);
        self.check_newer(cx);
        self.announce_jump(cx);
        let label = self.label.clone();
        focus::name_with(&self.focus, || format!("list:{label}"), cx);
        let focused = self.focus.is_focused(window);
        // The ring is for the keyboard only (§11.2), like every focus ring.
        let ringed = focused && window.last_input_was_keyboard();
        // Arriving (Tab, F6, a click): the newest row on screen is active.
        if focused && self.active.is_none() {
            self.active = self.newest_on_screen();
        }
        let away = self.is_away();
        self.drawn.borrow_mut().clear();

        let rows = self.rows(focused, ringed, cx);
        let list = gpui::list(self.state.clone(), move |ix, window, cx| {
            rows.row(ix, window, cx)
        })
        .size_full();
        let theme: &Theme = cx.theme();
        let bg = theme.colors.bg_app;

        div()
            .id("virtual-list")
            .key_context(focus::ROVING)
            .track_focus(&self.focus)
            .role(Role::List)
            .aria_label(self.label.clone())
            .relative()
            .size_full()
            .bg(bg)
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
            .child(list)
            .child(self.after_layout(away, cx))
            .child(scroll::list_scrollbar(
                "virtual-list-scrollbar",
                &self.state,
            ))
    }
}
