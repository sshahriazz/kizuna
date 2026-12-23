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
use super::fades::{Fade, Fades, arrival_window};
use super::row::{Plate, slot};
use super::{LOAD_AHEAD, RenderRow, RowShown, VirtualList, VirtualListEvent, while_drawing};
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
    hovered: Option<usize>,
    /// The keyboard's row shows the ring (keyboard focus, or any focus while rings are
    /// always shown).
    ringed: bool,
    /// The keyboard's row is lit (`bg-hover`): keyboard focus only, whatever the rings do.
    lit: bool,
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
        let opacity = match self.fades.sample(ix, &arrival, &removal, window, cx) {
            Fade::Shown => 1.0,
            Fade::Partly(opacity) => opacity,
            Fade::Gone => {
                // Its fade has ended: the gap closes in this frame. Not recorded as drawn, so
                // the next render takes it out (`settle_leaving`).
                let this = self.this.clone();
                cx.defer(move |cx| {
                    this.update(cx, |_, cx| cx.notify()).ok();
                });
                return div().into_any_element();
            }
        };
        let current = self.active == Some(ix);
        let shown = RowShown {
            hovered: self.hovered == Some(position),
            current,
            // Like the plate, only while the keyboard moves: a click into the list makes the
            // newest row the keyboard's place, and a toolbar there would read as a selection.
            keyboard: current && self.lit,
        };
        let row = while_drawing(shown, || (self.render_row)(position, window, cx));
        let space = row.space_before;
        let plate = Plate {
            position,
            total: self.total,
            // Lit only while the keyboard moves (§11.2): a click into the list makes the newest
            // row the keyboard's place, and lighting it then reads as a selection.
            // Always show focus rings adds the ring only, never this plate.
            active: current && self.lit,
            ringed: current && self.ringed,
            current,
            opacity,
        }
        .build(row, &theme);
        let hover = self.this.clone();
        let this = self.this.clone();
        let plate = plate
            .on_hover(move |over, _, cx| {
                // Redrawn as the pointer comes and goes, so its hover-only parts are built.
                hover
                    .update(cx, |list, cx| {
                        let now = if *over {
                            Some(position)
                        } else {
                            list.hovered.filter(|p| *p != position)
                        };
                        if list.hovered != now {
                            list.hovered = now;
                            cx.notify();
                        }
                    })
                    .ok();
            })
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
    ///
    /// GPUI lays the rows out inside `window.transact`, and tries again from another scroll
    /// top when a row asks to be scrolled into view (autoscroll). The frame is the list's own
    /// record, outside that rollback, so a discarded try's rows stay recorded: real rows near
    /// the view either way. Nothing in the list asks for autoscroll, so this is rare, and every
    /// use of the frame (the rows on screen, the ends, the mean) tolerates a few extra rows.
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
    /// Deleted rows that weren't drawn in the last frame are taken out: their fade ended (an
    /// ended fade draws nothing), or they were scrolled out mid-fade and nothing off screen
    /// runs (§7.4). Newest first, so the indices still to do don't move.
    fn settle_leaving(&mut self, cx: &mut Context<Self>) {
        for ix in self.fades.leaving().into_iter().rev() {
            if !self.drawn.borrow().contains(ix) {
                self.take_out(ix, cx);
            }
        }
    }

    /// After layout, in the same frame: after a width change, rows without a height get the
    /// estimate the rows just drawn give (`hints.rs`; the bar, painted after, counts them), and
    /// if the reader moved away from (or back to) the newest rows with this frame's scroll, or
    /// the row jumped to isn't in the middle yet (`centre.rs`), draw again.
    fn after_layout(&self, away: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let drawn = Rc::clone(&self.drawn);
        let hints = Rc::clone(&self.hints);
        let this = cx.entity().downgrade();
        let after = self.after;
        let centring = Rc::clone(&self.centring);
        let active = self.active;
        canvas(
            move |_, _, cx| {
                hints.apply(&state, &drawn.borrow());
                let row = active.and_then(|ix| drawn.borrow().get(ix).map(|d| d.bounds));
                let centred = Self::centre_on(&state, row, &centring);
                let len = state.item_count();
                let now_away = after > 0
                    || (len > 0
                        && state.logical_scroll_top().item_ix < len
                        && !drawn.borrow().contains(len - 1));
                if centred || now_away != away {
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

    fn rows(&self, ringed: bool, lit: bool, cx: &mut Context<Self>) -> Rows {
        Rows {
            first: self.first,
            total: self.total,
            len: self.state.item_count(),
            active: self.active,
            hovered: self.held_position().or(self.hovered),
            ringed,
            lit,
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
        if self.scrolled_by_reader.take() {
            cx.emit(VirtualListEvent::ReaderMoved);
        }
        let arrival = choreography::arrival(&cx.theme().motion).presence;
        let now = cx.background_executor().now();
        self.fades.expire(now, arrival_window(&arrival));
        self.step_glide(window, cx);
        // A held thumb or a glide moves the list and draws every frame.
        let busy = self.glide.is_some() || self.state.is_scrollbar_dragging();
        if busy {
            self.hints.moved();
        }
        // Rows that arrived in number get their estimate once the reader is still, before this
        // frame lays out (`hints.rs`); until then a frame callback checks the time, no render.
        self.hints.settle(&self.state, &self.drawn.borrow(), cx);
        let list = cx.entity().downgrade();
        self.hints
            .count_frames(&self.drawn.borrow(), busy, list, window);
        if self.is_at_bottom() {
            self.unseen = 0;
        }
        self.check_older(cx);
        self.check_newer(cx);
        self.announce_jump(cx);
        let label = self.label.clone();
        focus::name_with(&self.focus, || format!("list:{label}"), cx);
        let focused = self.focus.is_focused(window);
        // The ring is for the keyboard only (§11.2), like every focus ring, unless the person
        // asked to always see it.
        let ringed = focused && focus::rings_shown(window, cx);
        let lit = focused && window.last_input_was_keyboard();
        // Arriving (Tab, F6, a click): the newest row on screen is active.
        if focused && self.active.is_none() {
            self.active = self.newest_on_screen();
        }
        let away = self.is_away();
        // A held row not drawn took the part holding it with it.
        self.check_held();
        self.drawn.borrow_mut().clear();

        let rows = self.rows(ringed, lit, cx);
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
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.step(1, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            .on_action(cx.listener(|this, _: &SelectPrev, _, cx| {
                this.step(-1, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, _, cx| {
                let page = this.page();
                this.step(page, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, _, cx| {
                let page = this.page();
                this.step(-page, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| {
                this.go(0, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                let last = this.state.item_count().saturating_sub(1);
                this.go(last, cx);
                cx.emit(VirtualListEvent::ReaderMoved);
            }))
            // The list took the wheel; the page around it stays still.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(list)
            .child(self.after_layout(away, cx))
            .child(
                scroll::list_scrollbar("virtual-list-scrollbar", &self.state).on_move({
                    let took_over = Rc::clone(&self.took_over);
                    let scrolled_by_reader = Rc::clone(&self.scrolled_by_reader);
                    let hints = Rc::clone(&self.hints);
                    let centring = Rc::clone(&self.centring);
                    move || {
                        took_over.set(true);
                        centring.set(0);
                        scrolled_by_reader.set(true);
                        hints.moved();
                    }
                }),
            )
    }
}
