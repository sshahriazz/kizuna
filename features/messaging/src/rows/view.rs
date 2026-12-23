//! A row in a view of its own (docs/04 §7.3's Row cost, K7): what animates in a row (its tint,
//! its "Sending…" note, its sent check, its reaction chips, its playing emoji) redraws that row
//! and the list's frame, while every other row on screen is reused from its cache.
//!
//! GPUI lays a cached view out from its style alone, so a row is laid out at the height it
//! measured as it last drew, at the list's width then ([`super::RowViews::element`]). It draws
//! uncached, at its own height, whenever that isn't known: its first draw, a new width, a change
//! to what it shows or to its hover, and while the accessibility tree is on (GPUI adds a view's
//! nodes only as it lays it out), and while its height may change as it animates (the
//! "Sending…" note, a chip fading out).
//!
//! GPUI 0.3.16 redraws every cached view inside a cached view that redraws. The list, the
//! channel screen and the main column above it are cached regions today, so a row's notify
//! still redraws every row on screen; the rows are reused only once the views above them are
//! thin and uncached (F-S6).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _, Window, div};
use kizuna_session::rendered;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::virtual_list::{RowShown, while_drawing};

use super::cache::Prepared;
use super::motion::{Arrival, RowMotion, Shape};
use super::{Acts, draw};
use crate::names::ROW_VIEW;

/// One row of the list, drawn from its parts put together once.
pub struct RowView {
    pub(super) prepared: Rc<Prepared>,
    pub(super) shown: RowShown,
    acts: Acts,
    /// A message's motion (none for the other rows).
    pub(super) motion: Option<RowMotion>,
    /// The list's width, as the screen measures it each frame before the list draws.
    width: Rc<Cell<Pixels>>,
    /// The list's width as it last drew (`None`: not yet).
    pub(super) drawn_width: Option<Pixels>,
    /// Its height as it last drew.
    pub(super) height: Rc<Cell<Pixels>>,
    /// The height it is laid out at, cached, this frame (`None`: drawn uncached).
    pub(super) cached_at: Cell<Option<Pixels>>,
    /// Draw it uncached next: what it shows changed.
    pub(super) redraw: bool,
    /// The list's last pass that drew it ([`super::RowViews`]).
    pub(super) seen: u64,
}

impl RowView {
    pub fn new(
        prepared: Rc<Prepared>,
        acts: Acts,
        width: Rc<Cell<Pixels>>,
        arrived: Option<Arrival>,
        now: Instant,
    ) -> Self {
        let motion = match &*prepared {
            Prepared::Message(m) => Some(RowMotion::new(Shape::of(m), arrived, now)),
            _ => None,
        };
        Self {
            prepared,
            shown: RowShown::default(),
            acts,
            motion,
            width,
            drawn_width: None,
            height: Rc::default(),
            cached_at: Cell::new(None),
            redraw: true,
            seen: 0,
        }
    }

    /// What the row shows now (`prepared`, standing as `shown`): a change draws it afresh, and
    /// starts its motion if the row drew last time the list did (`live`); otherwise it is
    /// simply as it now stands.
    pub fn set(&mut self, prepared: &Rc<Prepared>, shown: RowShown, now: Instant, live: bool) {
        if !Rc::ptr_eq(&self.prepared, prepared) {
            self.prepared = Rc::clone(prepared);
            if let (Some(motion), Prepared::Message(m)) = (&self.motion, &**prepared) {
                motion.changed(Shape::of(m), now, live);
            }
            self.redraw = true;
        }
        if self.shown != shown {
            self.shown = shown;
            self.redraw = true;
        }
    }

    /// Its motion, if it is a message.
    #[must_use]
    pub const fn motion(&self) -> Option<&RowMotion> {
        self.motion.as_ref()
    }
}

impl Render for RowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(ROW_VIEW, cx);
        self.redraw = false;
        let (prepared, acts, motion) = (&self.prepared, &self.acts, self.motion.as_ref());
        let row = while_drawing(self.shown, || draw(prepared, acts, motion, window, cx));
        self.drawn_width = Some(self.width.get());
        if self.cached_at.get().is_none() {
            // Not known until it is on screen: the list lays out rows past its edges too.
            self.height.set(Pixels::ZERO);
        }
        // Laid out at a height it no longer has: laid out again next frame.
        let measure = a11y::measure_laid_out(&self.height, self.cached_at.get());
        div().relative().w_full().child(row).child(measure)
    }
}
