//! The emoji picker (docs/04 §9.9 "Emoji picker", §8.8.4 "The picker"; §7.3 rows 9, 44 and
//! 57–61): a popover `size-emoji-picker-width` by `size-emoji-picker-height` attached to its
//! trigger, holding the search field, the category tabs, the grid, and the preview footer with
//! the skin-tone button.
//!
//! - **Grid:** every category in one scrolling list (GPUI's `list()`, so only the rows in view
//!   are laid out), each under its heading, nine `size-emoji-cell` cells a row with stills at
//!   `size-emoji-picker` ([`super::emoji_still`]: a cell never animates). One Tab stop; the
//!   keyboard's cell is the grid's active descendant (`keys.rs`, `model.rs`).
//! - **Search** replaces the grid with "Results" as you type, and says how many in the live
//!   region ("12 emoji"); Enter in the field picks the first.
//! - **Frequently used** and the **skin tone** are `EmojiPrefs` ([`super::prefs`]): a pick
//!   counts one use; the tone applies to every entry that takes one (`tones.rs`).
//! - **Preview footer:** the emoji of the latest input, the pointer's or the keyboard's (a
//!   keyboard move takes it from the pointer), playing as §8.8.3 says (looping while the
//!   pointer rests on its cell, once when the keyboard reaches it), hidden from the tree.
//! - **Headings:** each cell carries its category as its description, and the live region
//!   says the category when the keyboard crosses into the next.
//! - **Parts:** the header, the grid and the footer are cached views (`parts.rs`), so the
//!   preview playing redraws the footer alone.
//!
//! The owner opens it in a [`crate::overlay::Slot`] with [`crate::overlay::Kind::Popover`],
//! hears [`PickerEvent::Picked`], and moves focus after a pick that closes it as §8.8.4 says
//! (the composer, the status button, or the message's new chip); the slot gives focus back to
//! the trigger otherwise.

mod keys;
mod model;
mod parts;
mod preview;
mod render;
#[cfg(test)]
mod tests;
mod tones;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, ListAlignment, ListOffset, ListState, Pixels, SharedString, Subscription, Window,
    px,
};

use self::parts::{Parts, Which};
use super::catalog::{Ref, SkinTone, catalog};
use super::play::{Cause, Playback};
use super::{prefs, search};
use crate::ActiveTheme as _;
use crate::form::TextField;
use crate::motion::Presence;
use crate::overlay::{Overlay, Shown, Side};
use crate::text_editor::TextEditorEvent;

pub use model::{COLUMNS, Grid};

/// What opened the picker: its name, and what a pick is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    /// `add-reaction`: the hover toolbar, the add chip, the More menu, + on a message.
    Reaction,
    /// The composer's `smile` button.
    Composer,
    /// The custom status editor's emoji button.
    Status,
    /// A forum tag's emoji button.
    Tag,
}

impl Opener {
    /// The dialog's accessible name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Reaction => "Add a reaction",
            Self::Composer => "Choose an emoji",
            Self::Status => "Choose a status emoji",
            Self::Tag => "Choose a tag emoji",
        }
    }
}

/// What the picker tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEvent {
    /// `emoji` was picked: the sequence to send (fully qualified, in your tone). `stay`:
    /// Shift+Enter kept the picker open; otherwise it closes at once ([`DismissEvent`]).
    Picked { emoji: SharedString, stay: bool },
}

/// A popover on the grid: the skin tones, or one emoji's variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Aside {
    Tones { cursor: usize },
    Variants { cell: usize, cursor: usize },
}

/// The emoji picker. Make it with [`EmojiPicker::new`] inside [`crate::overlay::Slot::open`].
pub struct EmojiPicker {
    opener: Opener,
    trigger: Bounds<Pixels>,
    side: Side,
    shown: Shown,
    container: FocusHandle,
    field: Entity<TextField>,
    grid_focus: FocusHandle,
    tone_focus: FocusHandle,
    aside_focus: FocusHandle,
    grid: Rc<Grid>,
    list: ListState,
    query: String,
    /// The keyboard's cell.
    cursor: usize,
    /// The pointer's cell, until the keyboard moves.
    hovered: Option<usize>,
    /// The emoji in the preview footer and its playback, then the one shown before it (kept, so
    /// a loop the keyboard took over ends at rest and a play asked for isn't lost).
    preview: [Option<(Ref, Playback)>; 2],
    /// The category the keyboard last crossed into, said in the live region.
    crossed: Option<&'static str>,
    /// The grid drew its keyboard ring last time.
    ring: Rc<Cell<bool>>,
    /// The tab shown selected, as the header last drew it.
    tab_drawn: Rc<Cell<Option<usize>>>,
    /// The keyboard moved: the list scrolls its cell into view as it lays out, so the tab in
    /// view is checked the frame after.
    revealing: Cell<bool>,
    /// The header, the grid and the footer as cached views, made at the first render.
    parts: Option<Parts>,
    aside: Option<Aside>,
    /// The popover last opened, drawn while it fades out.
    aside_drawn: Option<Aside>,
    /// The open popover fading in and out (rows 9 and 60).
    aside_shown: Presence,
    /// The grid's height, measured as it is drawn: Page Up and Page Down go by its rows.
    grid_height: Rc<Cell<Pixels>>,
    /// The panel's bounds, for placing the variants popover by its cell.
    panel: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DismissEvent> for EmojiPicker {}
impl EventEmitter<PickerEvent> for EmojiPicker {}

impl Focusable for EmojiPicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for EmojiPicker {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The search field.
    fn first_focus(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle(cx)
    }
}

impl EmojiPicker {
    /// A picker opened by `opener` on `side` of `trigger` (where its control was drawn:
    /// [`crate::overlay::TriggerBounds::get`]).
    pub fn new(
        opener: Opener,
        trigger: Bounds<Pixels>,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::filter("Search emoji", cx));
        let editor = field.read(cx).editor().clone();
        let typed = cx.subscribe_in(&editor, window, |this, _, event, window, cx| match event {
            TextEditorEvent::Changed => this.searched(window, cx),
            TextEditorEvent::Submit => this.submit(window, cx),
        });
        let grid = Rc::new(Self::grid_for("", cx));
        let overdraw = cx.theme().layout.list_overdraw;
        Self {
            opener,
            trigger,
            side,
            shown: Shown::new(),
            container: cx.focus_handle(),
            field,
            grid_focus: cx.focus_handle().tab_stop(true),
            tone_focus: cx.focus_handle().tab_stop(true),
            aside_focus: cx.focus_handle(),
            list: ListState::new(grid.lines().len(), ListAlignment::Top, overdraw),
            grid,
            query: String::new(),
            cursor: 0,
            hovered: None,
            preview: [None, None],
            crossed: None,
            ring: Rc::default(),
            tab_drawn: Rc::default(),
            revealing: Cell::new(false),
            parts: None,
            aside: None,
            aside_drawn: None,
            aside_shown: Presence::new(),
            grid_height: Rc::new(Cell::new(px(0.))),
            panel: Rc::default(),
            _subscriptions: vec![typed],
        }
    }

    /// The grid for `query`: browsing when it is blank, else its results.
    fn grid_for(query: &str, cx: &App) -> Grid {
        let prefs = prefs::get(cx);
        let catalog = catalog();
        if query.trim().is_empty() {
            return Grid::browse(catalog, &prefs.frequent(), prefs.tone());
        }
        let uses = |i: u32| catalog.base(i).map_or(0, |e| prefs.count(&e.text));
        Grid::results(catalog, &search::index().search(query, uses), prefs.tone())
    }

    /// Makes the grid afresh (a search, a new tone), keeping the keyboard's cell in range. The
    /// pointer's cell goes with the old grid: its loop finishes its cycle and rests.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.unhover(cx);
        self.grid = Rc::new(Self::grid_for(&self.query, cx));
        self.list.reset(self.grid.lines().len());
        self.cursor = self.cursor.min(self.grid.len().saturating_sub(1));
        self.crossed = None;
        cx.notify();
    }

    /// The field's text changed: the results replace the grid at once (row 59).
    fn searched(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let query = self
            .field
            .read(cx)
            .editor()
            .read(cx)
            .editor()
            .text()
            .to_owned();
        if query == self.query {
            return;
        }
        self.query = query;
        self.cursor = 0;
        self.rebuild(cx);
        self.list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
    }

    /// Enter in the field: picks the first result when there is a search and a result.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.query.trim().is_empty() && !self.grid.is_empty() {
            self.pick(0, false, window, cx);
        }
    }

    /// The live region's words: how many results ("12 emoji") while searching, else the
    /// category the keyboard last crossed into.
    fn live_words(&self) -> Option<SharedString> {
        if self.query.trim().is_empty() {
            return self.crossed.map(SharedString::new_static);
        }
        let n = self.grid.len();
        Some(format!("{} emoji", crate::text::grouped(n)).into())
    }

    /// Picks cell `n`: counts one use (of the entry, so your tone follows a later change) and
    /// tells the owner; closes at once unless `stay`.
    pub(super) fn pick(
        &mut self,
        n: usize,
        stay: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, _, cell)) = self.grid.cell(n) else {
            return;
        };
        self.picked(cell.shown, cell.base, stay, window, cx);
    }

    /// Picks `shown`, counting `counted` as used.
    fn picked(
        &mut self,
        shown: Ref,
        counted: Ref,
        stay: bool,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let catalog = catalog();
        let (Some(emoji), Some(entry)) = (catalog.get(shown), catalog.get(counted)) else {
            return;
        };
        let used = entry.text.to_string();
        prefs::update(cx, |p| p.used(&used));
        // A status holds one emoji: a pick always closes, Shift+Enter included (§8.8.4).
        let stay = stay && !matches!(self.opener, Opener::Status | Opener::Tag);
        cx.emit(PickerEvent::Picked {
            emoji: SharedString::from(emoji.text.to_string()),
            stay,
        });
        if !stay {
            self.shown.close_now();
            cx.emit(DismissEvent);
        }
    }

    /// The keyboard reaches cell `n`: it scrolls into view and its emoji plays once in the
    /// preview, which it takes from the pointer; crossing into the next category says it.
    pub(super) fn go(&mut self, n: usize, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let from = self.grid.cell(self.cursor).map(|(section, _, _)| section);
        self.cursor = n.min(self.grid.len().saturating_sub(1));
        self.unhover(cx);
        self.revealing.set(true);
        let line = self.grid.line_of(self.cursor);
        if self.list.bounds_for_item(line).is_some()
            || line <= self.list.logical_scroll_top().item_ix
        {
            self.list.scroll_to_reveal_item(line);
        } else {
            // Not drawn yet, so not measured (⌘↓, a far tab): its line goes to the top and the
            // list fills the view upward from the end if it must.
            self.list.scroll_to(ListOffset {
                item_ix: line,
                offset_in_item: px(0.),
            });
        }
        if let Some((section, _, cell)) = self.grid.cell(self.cursor) {
            if from.is_some_and(|from| from != section) {
                self.crossed = self.grid.sections().get(section).map(|s| s.kind.heading());
            }
            self.preview_of(cell.shown).play(Cause::Keyboard, now);
        }
        cx.notify();
    }

    /// The pointer came onto cell `n` (`on`) or left it. Redraws the footer, and the grid only
    /// if it showed its keyboard ring (the pointer moving takes it away).
    ///
    /// The pointer comes onto the next cell before it leaves the last (hover changes go out in
    /// the order the cells were painted, back to front), so coming onto one ends the last's
    /// hover too: its loop finishes its cycle, and coming back to it loops it again.
    pub(super) fn hover(&mut self, n: usize, on: bool, cx: &mut Context<Self>) {
        if on {
            if self.hovered != Some(n) {
                self.unhover(cx);
            }
            self.hovered = Some(n);
            if let Some((_, _, cell)) = self.grid.cell(n) {
                let now = cx.background_executor().now();
                self.preview_of(cell.shown).hover(true, now);
            }
        } else if self.hovered == Some(n) {
            self.unhover(cx);
        } else {
            return;
        }
        match &self.parts {
            Some(parts) => {
                parts.redraw(Which::Footer, cx);
                if self.ring.get() {
                    parts.redraw(Which::Grid, cx);
                }
            }
            None => cx.notify(),
        }
    }

    /// The pointer's cell, if any, is no longer hovered: its loop finishes its cycle and rests.
    fn unhover(&mut self, cx: &App) {
        if let Some((_, _, cell)) = self.hovered.take().and_then(|h| self.grid.cell(h)) {
            let now = cx.background_executor().now();
            self.preview_of(cell.shown).hover(false, now);
        }
    }

    /// The preview's playback for `emoji`: the one it has if it is shown now or was just
    /// before, else a new one (the one before it is let go).
    fn preview_of(&mut self, emoji: Ref) -> Playback {
        let shows =
            |slot: &Option<(Ref, Playback)>| slot.as_ref().is_some_and(|(e, _)| *e == emoji);
        let [now, before] = &mut self.preview;
        if shows(before) {
            std::mem::swap(now, before);
        } else if !shows(now) {
            *before = now.replace((emoji, Playback::new()));
        }
        now.as_ref().map_or_else(Playback::new, |(_, p)| p.clone())
    }

    /// Category tab `tab`: the grid jumps to its heading at once (row 59), the keyboard's cell
    /// to its first emoji.
    pub(super) fn jump(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(section) = self.grid.section_of_tab(tab) else {
            return;
        };
        if let Some(line) = self.grid.heading_line(section) {
            self.list.scroll_to(ListOffset {
                item_ix: line,
                offset_in_item: px(0.),
            });
        }
        self.cursor = self.grid.first_cell(section).unwrap_or(0);
        self.crossed = None;
        cx.notify();
    }

    /// Redraws the header if the tab in view isn't the one it shows. Never while GPUI holds
    /// the list's state (its scroll handler): after it, and the frame after the keyboard moved.
    fn follow_tab(&self, cx: &mut Context<Self>) {
        if self.tab_in_view() != self.tab_drawn.get()
            && let Some(parts) = &self.parts
        {
            parts.redraw(Which::Header, cx);
        }
    }

    /// The selected tab: the category whose heading is in view; none for results.
    fn tab_in_view(&self) -> Option<usize> {
        let top = self.list.logical_scroll_top().item_ix;
        let section = self.grid.section_of_line(top)?;
        self.grid.sections().get(section)?.kind.tab()
    }

    /// Chooses `tone`: every entry that takes one shows it, here and from now on.
    pub(super) fn set_tone(&mut self, tone: SkinTone, cx: &mut Context<Self>) {
        if prefs::get(cx).tone() != tone {
            prefs::update(cx, |p| p.set_tone(tone));
            self.rebuild(cx);
        }
    }

    /// Rows in view, for Page Up and Page Down.
    fn rows_in_view(&self, cx: &App) -> usize {
        let cell = cx.theme().size.emoji_cell;
        let rows = self.grid_height.get() / cell;
        (rows.floor() as usize).max(1)
    }
}
