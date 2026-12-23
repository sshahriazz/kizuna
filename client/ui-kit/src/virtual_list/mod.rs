//! The virtual list (docs/04 §9.6 Message list): a list of any length on GPUI's `list()` that
//! lays out only the rows on screen, plus `list_overdraw` either side. Ported from v1, where it
//! was proven, with v2's motion, tokens and height estimates.
//!
//! Built for the message list, so the newest row is at the bottom:
//!
//! - **Anchored.** At the bottom it stays there as rows arrive. Scrolled up, nothing moves; the
//!   rows that arrive meanwhile are counted ([`VirtualList::jump`], for the jump pill, K17),
//!   and [`VirtualList::jump_to_latest`] goes back down: within two screens the scroll glides
//!   there on `spring-settle` (§7.3 row 23), farther (or under reduce motion) it jumps.
//! - **Lazy history.** Only part of the whole set is loaded. Near the oldest loaded row the list
//!   emits [`VirtualListEvent::NeedOlder`]; the owner loads a page and calls
//!   [`VirtualList::prepend`]. What is on screen does not move.
//! - **A window on long history:** an owner that keeps only part of the history may also leave
//!   the newest rows unloaded. It replaces loaded rows with [`VirtualList::splice`] (rows on
//!   screen stay put) and says how many are unloaded either side with
//!   [`VirtualList::set_unloaded`]. Near the newest loaded row the list then emits
//!   [`VirtualListEvent::NeedNewer`]; rows that arrive are counted without loading; and going
//!   back to the newest emits [`VirtualListEvent::NeedLatest`] for the owner to load them and
//!   [`VirtualList::reset`].
//! - **Height estimates.** A row not laid out yet counts at the mean height of the rows drawn,
//!   so the scrollbar is near right before rows are measured (GPUI's size hints), and settles as
//!   they are. After a width change the hint is given in the frame that drew the rows; a page
//!   of history (or any rows arriving in number) is hinted once the reader has left the list
//!   still for `delay-list-settle`, never mid-scroll. What it costs (the overdraw's measured rows
//!   laid out once more) and when the list pays it is in `hints.rs`. A row that changes height
//!   ([`VirtualList::remeasure`]) is laid out again with nothing on screen moving.
//! - **Motion** (§7.1, §7.3): a row added at the bottom ([`VirtualList::push`]: your own send,
//!   row 25, or one that came in, row 30) makes its room at once and fades in
//!   (`duration-arrive`; the reduced fade under reduce motion; its tint is the row's, a
//!   `motion::Tint`). A deleted row ([`VirtualList::remove`]) fades out where it is, then its
//!   gap closes at once. The fades are kept by the list, so a row scrolled out and back doesn't
//!   replay, an arrival that never drew doesn't play late, and nothing slides or re-wraps.
//! - **Screen readers** get each row's position in the *whole* set ("message 3,412 of
//!   100,000") although only the rows on screen exist in the tree.
//! - **Keyboard.** The list is one Tab stop. ↑ ↓ move between rows, Page Up / Page Down by a
//!   screenful, Home / End to the oldest loaded and the newest. The active row is the list's
//!   active descendant, so a screen reader reads it as focused; its plate shows `bg-hover` and
//!   `ring-focus` (keyboard only), and it scrolls into view only when it isn't.
//!
//! The owner draws a row from its position in the whole set (0 = oldest) and gives the label
//! screen readers hear for it. While it draws, [`drawing`] says whether the row is hovered or
//! the keyboard's place, so parts shown only then are built only then. Message rows should be cached views, so a row's fade re-renders
//! only the list's frame (§7.3's Row cost).

mod centre;
mod drawn;
mod edit;
mod ends;
mod fades;
mod hints;
mod hold;
mod keys;
mod latest;
mod preview;
mod render;
mod row;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, EventEmitter, FocusHandle, Focusable, ListAlignment,
    ListState, Pixels, SharedString, Window,
};

use crate::ActiveTheme as _;
use crate::motion::Spring;
use drawn::Frame;
use fades::Fades;
pub use fades::arrival_window;
use hints::Hints;
pub use row::lone_plate;

/// Within this many rows of the oldest (or newest) loaded one, ask for more.
pub const LOAD_AHEAD: usize = 40;

/// One drawn row.
pub struct Row {
    /// What a screen reader hears for the row ("Mei Chen, 10:42, Hello").
    pub label: SharedString,
    pub element: AnyElement,
    /// Space above the row that is not part of it (between groups of messages): outside its
    /// hover fill and its focus ring. A theme value (`space-message-group`), or zero.
    pub space_before: Pixels,
    /// Drawn under the row's element, outside its hover fill and focus ring but part of the
    /// row (one list item, heard in its label, scrolling and revealed with it): a thread's
    /// replies divider under the root leading them.
    pub trail: Option<AnyElement>,
}

impl Row {
    /// A row with no space above it.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, element: impl gpui::IntoElement) -> Self {
        Self {
            label: label.into(),
            element: element.into_any_element(),
            space_before: Pixels::ZERO,
            trail: None,
        }
    }

    /// Space above the row, outside it.
    #[must_use]
    pub fn space_before(mut self, space: Pixels) -> Self {
        self.space_before = space;
        self
    }

    /// `trail` drawn under the row's element, outside its fill and ring, part of the row (a
    /// thread's replies divider under its root).
    #[must_use]
    pub fn trail(mut self, trail: impl gpui::IntoElement) -> Self {
        self.trail = Some(trail.into_any_element());
        self
    }
}

/// Draws the row at a position in the whole set (0 = oldest).
pub type RenderRow = dyn Fn(usize, &mut Window, &mut App) -> Row;

/// How the row being drawn stands: what a row shows only on hover or at the keyboard's place
/// (a continuation's time, a tooltip's state) is built only then, not laid out hidden.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RowShown {
    /// The pointer is over it.
    pub hovered: bool,
    /// It is the keyboard's place.
    pub current: bool,
    /// It is the keyboard's place while the keyboard moves in the focused list (as the plate is
    /// lit): the message's hover toolbar shows there (docs/04 §9.6 "Keyboard place"), as it
    /// does under the pointer.
    pub keyboard: bool,
}

impl RowShown {
    /// Hovered or the keyboard's place.
    #[must_use]
    pub const fn hot(self) -> bool {
        self.hovered || self.current
    }

    /// Hovered, or the keyboard's place while the list has focus: where a message's hover
    /// toolbar shows.
    #[must_use]
    pub const fn acting(self) -> bool {
        self.hovered || self.keyboard
    }
}

thread_local! {
    /// The row the list is drawing, while its owner's `render_row` runs.
    static DRAWING: Cell<Option<RowShown>> = const { Cell::new(None) };
}

/// How the row being drawn stands, read while a list's `render_row` runs (`None` outside one:
/// a part drawn on its own, as in the Gallery, shows everything as it would on hover).
#[must_use]
pub fn drawing() -> Option<RowShown> {
    DRAWING.with(Cell::get)
}

/// Runs `f` as drawing a row that stands as `shown`. The list does this around its owner's
/// `render_row`; an owner that draws a row in a view of its own (a cached row view, so a row
/// that animates redraws only itself) does it again as that view renders.
pub fn while_drawing<R>(shown: RowShown, f: impl FnOnce() -> R) -> R {
    let before = DRAWING.with(|d| d.replace(Some(shown)));
    let out = f();
    DRAWING.with(|d| d.set(before));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualListEvent {
    /// The reader is near the oldest loaded row and there is older history: load some and
    /// [`VirtualList::prepend`] it. Sent once until then.
    NeedOlder,
    /// The reader is near the newest loaded row and newer rows aren't loaded: load some and
    /// [`VirtualList::splice`] them in. Sent once until [`VirtualList::set_unloaded`].
    NeedNewer,
    /// Back to the newest with the newest rows not loaded: load them and
    /// [`VirtualList::reset`].
    NeedLatest,
    /// [`VirtualList::jump`] changed: redraw the jump pill.
    JumpChanged,
    /// The deleted row at this position faded out and was taken out: drop its data now.
    Removed(usize),
    /// The reader moved the list themselves: the wheel, the scrollbar, the keyboard or the jump
    /// pill (not [`VirtualList::select`] or a load). Sent once per move.
    ReaderMoved,
}

/// What the jump pill offers (K17 draws it; the list keeps the count).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    /// This many rows arrived while the reader was scrolled up ("3 new messages").
    New(usize),
    /// The reader is far from the newest rows ("Jump to present").
    Present,
}

pub struct VirtualList {
    label: SharedString,
    state: ListState,
    focus: FocusHandle,
    /// Position in the whole set of the first loaded row.
    first: usize,
    /// Rows in the whole set, loaded or not.
    total: usize,
    /// Rows in the whole set after the newest loaded one.
    after: usize,
    /// The keyboard's place (a loaded index).
    active: Option<usize>,
    /// The row under the pointer (a position in the whole set).
    hovered: Option<usize>,
    /// The row a part of it drawn outside its plate holds as hovered while the pointer is on
    /// that part ([`VirtualList::hold_hover`]).
    held: Option<hold::Held>,
    /// Rows that arrived while the reader was scrolled up.
    unseen: usize,
    /// `NeedOlder` went out and nothing has been prepended since.
    waiting: bool,
    /// `NeedNewer` went out and nothing has been loaded since.
    waiting_newer: bool,
    /// Where each row was drawn in the last frame.
    drawn: Rc<RefCell<Frame>>,
    fades: Fades,
    /// Gliding to the newest row (§7.3 row 23): the distance still to go.
    glide: Option<Spring>,
    /// The reader scrolled the list (the wheel or the bar) since a glide started.
    took_over: Rc<Cell<bool>>,
    /// The reader scrolled the list (the wheel or the bar) since the last render, which sends
    /// [`VirtualListEvent::ReaderMoved`] for it.
    scrolled_by_reader: Rc<Cell<bool>>,
    /// The height estimates for rows not laid out yet.
    hints: Rc<Hints>,
    /// Frames left to bring the row jumped to (the active one) to the middle (`centre.rs`).
    centring: Rc<Cell<u8>>,
    /// What [`Self::jump`] was when last announced.
    announced: Option<Jump>,
    render_row: Rc<RenderRow>,
}

impl EventEmitter<VirtualListEvent> for VirtualList {}

impl Focusable for VirtualList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VirtualList {
    /// A list named `label` of `total` rows, of which the newest `loaded` are loaded, showing
    /// the newest.
    pub fn new(
        label: impl Into<SharedString>,
        total: usize,
        loaded: usize,
        render_row: impl Fn(usize, &mut Window, &mut App) -> Row + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let loaded = loaded.min(total);
        // GPUI takes the overdraw only here. It is a layout rule, the same in every identity and
        // at every text size, so reading it once is not a cached theme value.
        let overdraw = cx.theme().layout.list_overdraw;
        let state = ListState::new(loaded, ListAlignment::Bottom, overdraw);
        let took_over = Rc::new(Cell::new(false));
        let scrolled_by_reader = Rc::new(Cell::new(false));
        let hints = Rc::<Hints>::default();
        let centring = Rc::<Cell<u8>>::default();
        state.set_scroll_handler({
            let took_over = Rc::clone(&took_over);
            let scrolled_by_reader = Rc::clone(&scrolled_by_reader);
            let hints = Rc::clone(&hints);
            let centring = Rc::clone(&centring);
            move |_, _, _| {
                took_over.set(true);
                centring.set(0);
                scrolled_by_reader.set(true);
                hints.moved();
            }
        });
        Self {
            label: label.into(),
            state,
            focus: cx.focus_handle().tab_stop(true),
            first: total - loaded,
            total,
            after: 0,
            active: None,
            hovered: None,
            held: None,
            unseen: 0,
            waiting: false,
            waiting_newer: false,
            drawn: Rc::default(),
            fades: Fades::default(),
            glide: None,
            took_over,
            scrolled_by_reader,
            hints,
            centring,
            announced: None,
            render_row: Rc::new(render_row),
        }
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

    /// Rows in the whole set after the newest loaded one.
    #[must_use]
    pub fn unloaded_after(&self) -> usize {
        self.after
    }

    /// The row under the pointer, a position in the whole set (tests).
    #[must_use]
    pub const fn hovered(&self) -> Option<usize> {
        self.hovered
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

    /// Where the active row was drawn in the last frame (window coordinates), to open its menu
    /// there.
    #[must_use]
    pub fn active_bounds(&self) -> Option<Bounds<Pixels>> {
        let ix = self.active?;
        self.drawn.borrow().get(ix).map(|d| d.bounds)
    }

    /// Positions (in the whole set) of the rows on screen in the last frame, oldest first: what
    /// the reader can see (read receipts, "jump to unread").
    #[must_use]
    pub fn rows_on_screen(&self) -> Vec<usize> {
        self.on_screen()
            .into_iter()
            .map(|ix| self.first + ix)
            .collect()
    }

    /// How opaque the row at `position` was drawn in the last frame (below 1 while it fades);
    /// `None` if it wasn't drawn.
    #[must_use]
    pub fn drawn_opacity(&self, position: usize) -> Option<f32> {
        let ix = position.checked_sub(self.first)?;
        self.drawn.borrow().get(ix).map(|d| d.opacity)
    }

    /// How far the list can scroll, as its scrollbar shows it: rows not yet laid out count at
    /// [`Self::row_estimate`].
    #[must_use]
    pub fn scroll_max(&self) -> Pixels {
        self.state.max_offset_for_scrollbar().y
    }

    /// How far down the list is scrolled, as its scrollbar shows it (`0` at the oldest loaded
    /// row, [`Self::scroll_max`] at the newest).
    #[must_use]
    pub fn scroll_offset(&self) -> Pixels {
        -self.state.scroll_px_offset_for_scrollbar().y
    }

    /// The height a row not yet laid out counts at: the mean of the rows drawn in the last
    /// frame (`None` before the first).
    #[must_use]
    pub fn row_estimate(&self) -> Option<Pixels> {
        self.drawn.borrow().estimate()
    }

    /// The loaded rows wholly on screen in the last frame, oldest first (or those partly on
    /// screen, if a single row is taller than the list).
    fn on_screen(&self) -> Vec<usize> {
        self.drawn.borrow().on_screen(self.state.viewport_bounds())
    }

    /// The loaded index of the row at `position`, if it is loaded.
    fn loaded_ix(&self, position: usize) -> Option<usize> {
        position
            .checked_sub(self.first)
            .filter(|ix| *ix < self.state.item_count())
    }
}
