//! The sidebar's rows as one virtual tree (docs/04 §9.5 "Sidebar", the gap audit's G146): the
//! shortcuts, the channels (with their note), Direct messages and the DMs (with theirs) are
//! the items of one GPUI `list()`, which lays out only the rows on screen and `list_overdraw`
//! either side, however long the lists are.
//!
//! - **Built near the screen.** The channel and DM models carry only the rows around what is
//!   drawn ([`MARGIN`] either side, moved in [`STEP`]s, never more than `Window::MAX_ROWS`);
//!   a row further away is a blank of a row's height until the list nears it. So a workspace
//!   with thousands of channels or DMs reaches all of them, not only the first 200.
//! - **One Tab stop, every row.** The roving list has an item for every row, built or not: a
//!   row not built is known by its place ("dm-row:812") and, once built, by what it is, keeping
//!   the same focus handle either way (`RovingList::set_keyed`). The list is told each row's
//!   handle (`ListState::splice_focusable`), so the focused row is drawn even scrolled out of
//!   view (focus is never lost to the wheel), and only again when a row's handle changes (a
//!   list grew or shrank, a DM moved to the top), never as the window moves.
//! - **Keys** move as before (↑ ↓ Home End, type-ahead over the rows built), and the row the
//!   keyboard lands on is scrolled into view; End reaches the last DM even when it isn't built
//!   (it is, the frame after).
//! - The shortcuts are the tree's first items (level 1, as in v1): GPUI has no `aria-owns`, so
//!   a virtual list's rows can only be in one container.

use std::ops::Range;

use gpui::{Context, FocusHandle, ListOffset, MouseButton, MouseDownEvent, Window, px};
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channel_list::ChannelListRow;
use kizuna_ui_kit::OpenContextMenu;
use kizuna_ui_kit::overlay::TriggerBounds;
use kizuna_ui_kit::prelude::*;

use super::{SHORTCUTS, Sidebar, channels, dms};
use crate::shell::nav::Place;
use crate::shell::sidebar_rows::{self as rows, NoteOf};

/// Rows built beyond those on screen, either side.
pub const MARGIN: usize = 50;
/// The windows move in steps this long (not with every row scrolled).
pub const STEP: usize = 25;

/// What the list holds, section by section: its items are made from it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shape {
    /// The channels' note (loading, a failure, none yet) shows.
    pub channel_note: bool,
    /// All the channel list's rows (categories and channels), built or not.
    pub channels: usize,
    /// All the DMs loaded, built or not.
    pub dms: usize,
    /// The DMs' note shows.
    pub dm_note: bool,
}

/// One item of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Shortcut(usize),
    ChannelNote,
    /// Row `i` of the channel list.
    Channel(usize),
    DmHeader,
    /// DM `i`.
    Dm(usize),
    DmNote,
}

impl Shape {
    const fn note(self) -> usize {
        self.channel_note as usize
    }

    /// The first channel row's place.
    pub const fn channel_start(self) -> usize {
        SHORTCUTS.len() + self.note()
    }

    /// Direct messages' place.
    pub const fn dm_header(self) -> usize {
        self.channel_start() + self.channels
    }

    /// The first DM's place.
    pub const fn dm_start(self) -> usize {
        self.dm_header() + 1
    }

    /// How many items the list has.
    pub const fn len(self) -> usize {
        self.dm_start() + self.dms + self.dm_note as usize
    }

    /// How many rows the roving list has (the notes are no rows).
    pub const fn rows(self) -> usize {
        SHORTCUTS.len() + self.channels + 1 + self.dms
    }

    /// The item at `place`.
    pub const fn item(self, place: usize) -> Item {
        if place < SHORTCUTS.len() {
            Item::Shortcut(place)
        } else if place < self.channel_start() {
            Item::ChannelNote
        } else if place < self.dm_header() {
            Item::Channel(place - self.channel_start())
        } else if place == self.dm_header() {
            Item::DmHeader
        } else if place < self.dm_start() + self.dms {
            Item::Dm(place - self.dm_start())
        } else {
            Item::DmNote
        }
    }

    /// The roving row of the item at `place` (none for a note).
    pub const fn row_of(self, place: usize) -> Option<usize> {
        match self.item(place) {
            Item::ChannelNote | Item::DmNote => None,
            Item::Shortcut(i) => Some(i),
            _ => Some(place - self.note()),
        }
    }

    /// The place of roving row `row`.
    pub const fn place_of(self, row: usize) -> usize {
        if row < SHORTCUTS.len() {
            row
        } else {
            row + self.note()
        }
    }
}

/// The rows of a section `start..start + total` to build while `seen` is drawn: [`MARGIN`]
/// either side, its ends on [`STEP`]s.
pub fn window_for(seen: &Range<usize>, start: usize, total: usize) -> RowWindow {
    let first = seen.start.saturating_sub(start).min(total);
    let last = seen.end.saturating_sub(start).min(total);
    let from = first.saturating_sub(MARGIN) / STEP * STEP;
    let to = last.saturating_add(MARGIN).div_ceil(STEP) * STEP;
    RowWindow::new(from, to.saturating_sub(from))
}

impl Sidebar {
    /// What the list holds now.
    pub(super) fn shape(&self) -> Shape {
        let channels = self.channels.as_ref().map(|f| f.model());
        Shape {
            channel_note: channels.is_some_and(|m| m.note.is_some()),
            channels: channels.map_or(0, |m| m.rows.total),
            dms: self.dms.model().rows.total,
            dm_note: self.dms.model().note.is_some(),
        }
    }

    /// The rows' keys and names for the roving list (a row not built is known by its place),
    /// which is the open place's, and the list told of any handle that changed. Only when a
    /// list or the place changed.
    pub(super) fn relabel(&mut self, cx: &mut Context<Self>) {
        let key = (
            self.channels.as_ref().map(|f| f.memo().builds()),
            self.dms.memo().builds(),
            self.place,
        );
        if self.labelled == Some(key) {
            return;
        }
        self.labelled = Some(key);
        let shape = self.shape();
        let mut keys: Vec<SharedString> = Vec::with_capacity(shape.rows());
        let mut labels: Vec<SharedString> = Vec::with_capacity(shape.rows());
        for (place, _) in SHORTCUTS {
            keys.push(format!("shortcut:{}", place.title()).into());
            labels.push(SharedString::new_static(place.title()));
        }
        let mut open = SHORTCUTS.iter().position(|(p, _)| Some(*p) == self.place);
        let model = self.channels.as_ref().map(|f| f.model());
        for i in 0..shape.channels {
            match model.and_then(|m| m.rows.get(i)) {
                Some(ChannelListRow::Category(c)) => {
                    keys.push(format!("group:{:?}", c.group).into());
                    labels.push(c.label.clone().into());
                }
                Some(ChannelListRow::Channel(c)) => {
                    if self.place == Some(Place::Channel(c.id)) {
                        open = Some(keys.len());
                    }
                    keys.push(format!("channel:{}", c.id).into());
                    labels.push(c.label.clone().into());
                }
                None => {
                    keys.push(format!("channel-row:{i}").into());
                    labels.push(SharedString::default());
                }
            }
        }
        keys.push(SharedString::new_static("dms"));
        labels.push(SharedString::new_static(rows::DMS));
        let dm_rows = &self.dms.model().rows;
        for i in 0..shape.dms {
            match dm_rows.get(i) {
                Some(row) => {
                    if self.place == Some(Place::Dm(row.channel)) {
                        open = Some(keys.len());
                    }
                    keys.push(format!("dm:{}", row.channel).into());
                    labels.push(row.label.clone().into());
                }
                None => {
                    keys.push(format!("dm-row:{i}").into());
                    labels.push(SharedString::default());
                }
            }
        }
        self.rows.set_keyed(keys, labels, cx);
        self.open = open;
        self.register(shape);
    }

    /// Tells the list each item's focus handle where one changed (and to measure those items
    /// again), keeping what is on screen where it is.
    fn register(&mut self, shape: Shape) {
        let handles: Vec<Option<FocusHandle>> = (0..shape.len())
            .map(|place| shape.row_of(place).map(|row| self.rows.handle(row)))
            .collect();
        let old = &self.registered;
        let same = |a: &Option<FocusHandle>, b: &Option<FocusHandle>| a == b;
        let head = old
            .iter()
            .zip(&handles)
            .take_while(|(a, b)| same(a, b))
            .count();
        if head == old.len() && head == handles.len() {
            return;
        }
        let tail = old[head..]
            .iter()
            .rev()
            .zip(handles[head..].iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        let replaced = head..old.len() - tail;
        let new = head..handles.len() - tail;
        let top = self.list.logical_scroll_top();
        self.list
            .splice_focusable(replaced.clone(), handles[new.clone()].iter().cloned());
        self.list.remeasure_items(new.clone());
        // What was on screen stays: past the change it moved with it.
        let item_ix = if top.item_ix >= replaced.end {
            top.item_ix - replaced.len() + new.len()
        } else {
            top.item_ix.min(handles.len().saturating_sub(1))
        };
        self.list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: top.offset_in_item,
        });
        self.registered = handles;
    }

    /// The places on screen (from the last layout).
    fn seen(&self, cx: &App) -> Range<usize> {
        let top = self.list.logical_scroll_top().item_ix;
        let row = cx.theme().size.row_nav;
        let height = self.list.viewport_bounds().size.height;
        // Rows are at least `size-row-nav` tall: no more fit.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a screenful of rows
        let fit = (height / row).ceil().max(0.0) as usize;
        top..top + fit + 1
    }

    /// Builds the rows around those on screen: the windows follow the scroll.
    pub(super) fn follow_scroll(&mut self, cx: &mut Context<Self>) {
        let shape = self.shape();
        let seen = self.seen(cx);
        let dm_window = window_for(&seen, shape.dm_start(), shape.dms);
        if self.dms.memo().args().window != dm_window {
            let mut args = self.dms.memo().args().clone();
            args.window = dm_window;
            self.dms.set_args(args, dms, cx);
        }
        if let Some(feed) = &mut self.channels {
            let window = window_for(&seen, shape.channel_start(), shape.channels);
            if feed.memo().args().window != window {
                let mut args = *feed.memo().args();
                args.window = window;
                feed.set_args(args, channels, cx);
            }
        }
    }

    /// The keyboard moved to row `row`: it is scrolled into view.
    pub(super) fn reveal(&self, row: usize) {
        self.list.scroll_to_reveal_item(self.shape().place_of(row));
    }

    /// Item `place` of the list, drawn (the list's callback).
    pub(super) fn item(
        &mut self,
        place: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shape = self.shape();
        let s = cx.theme().space;
        let element = match shape.item(place) {
            Item::Shortcut(i) => {
                let (place, glyph) = SHORTCUTS[i];
                let count = match place {
                    Place::Inbox => Some(self.inbox),
                    Place::Threads => Some(self.threads.model().unread),
                    _ => None,
                };
                let selected = self.place == Some(place);
                rows::shortcut(place, glyph, selected, count, &self.rows.handle(i), cx)
            }
            Item::ChannelNote => {
                match self.channels.as_ref().and_then(|f| f.model().note.clone()) {
                    Some(note) => rows::note(&note, NoteOf::Channels, &self.retry, cx),
                    None => div().into_any_element(),
                }
            }
            Item::Channel(i) => self.channel_row(i, window, cx),
            Item::DmHeader => rows::dm_header(&self.rows.handle(shape.rows() - shape.dms - 1)),
            Item::Dm(i) => self.dm_row(i, shape, window, cx),
            Item::DmNote => match self.dms.model().note.clone() {
                Some(note) => rows::note(&note, NoteOf::Dms, &self.dm_retry, cx),
                None => div().into_any_element(),
            },
        };
        // The gaps the column had: `space-2` above the shortcuts, `space-3` above the tree's
        // first row, `space-0-5` between rows, `space-2` under the last.
        let top = if place == 0 {
            s.s2
        } else if place == SHORTCUTS.len() {
            s.s3
        } else if shape.item(place) == Item::DmNote {
            s.s2 - s.s0_5
        } else {
            px(0.)
        };
        let bottom = if place + 1 == shape.len() {
            s.s2
        } else {
            s.s0_5
        };
        div()
            .w_full()
            .pt(top)
            .pb(bottom)
            .child(element)
            .into_any_element()
    }

    /// A blank of a row's height for row `row` not built yet; it keeps its focus if it has it.
    fn blank(&self, row: usize, window: &Window, cx: &App) -> AnyElement {
        let handle = self.rows.handle(row);
        let blank = div().w_full().h(cx.theme().size.row_nav);
        if handle.is_focused(window) {
            blank.track_focus(&handle).into_any_element()
        } else {
            blank.into_any_element()
        }
    }

    /// Channel list row `i`, with its menu (right-click, Shift+F10).
    fn channel_row(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row_index = SHORTCUTS.len() + i;
        let Some(model) = self.channels.as_ref().map(|f| f.model().clone()) else {
            return self.blank(row_index, window, cx);
        };
        let Some(row) = model.rows.get(i) else {
            return self.blank(row_index, window, cx);
        };
        let handle = self.rows.handle(row_index);
        let row = match row {
            ChannelListRow::Category(c) => {
                rows::category(c, i, model.may_create_channels, &handle, cx)
            }
            ChannelListRow::Channel(c) => {
                let selected = self.place == Some(Place::Channel(c.id));
                rows::channel(c, i, selected, &handle, cx)
            }
        };
        if self.row_bounds.len() <= i {
            self.row_bounds.resize_with(i + 1, TriggerBounds::new);
        }
        let bounds = self.row_bounds[i].track();
        div()
            .id(("sidebar-row-menu", i))
            .relative()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                    s.open_menu(i, Some(e.position), window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_action(cx.listener(move |s, _: &OpenContextMenu, window, cx| {
                s.open_menu(i, None, window, cx);
            }))
            .child(row)
            .child(bounds)
            .into_any_element()
    }

    /// DM `i`.
    fn dm_row(
        &mut self,
        i: usize,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row_index = shape.rows() - shape.dms + i;
        let Some(row) = self.dms.model().rows.get(i).cloned() else {
            return self.blank(row_index, window, cx);
        };
        let channel = row.channel;
        let selected = self.place == Some(Place::Dm(channel));
        kizuna_feature_dms::sidebar_row(&row, selected, &self.rows.handle(row_index))
            .on_click(cx.listener(move |sidebar, _, _, cx| sidebar.open(Place::Dm(channel), cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_rows_and_items_agree() {
        let shape = Shape {
            channel_note: true,
            channels: 3,
            dms: 2,
            dm_note: true,
        };
        assert_eq!(shape.len(), 4 + 1 + 3 + 1 + 2 + 1);
        assert_eq!(shape.rows(), 4 + 3 + 1 + 2);
        assert_eq!(shape.item(4), Item::ChannelNote);
        assert_eq!(shape.item(5), Item::Channel(0));
        assert_eq!(shape.item(8), Item::DmHeader);
        assert_eq!(shape.item(10), Item::Dm(1));
        assert_eq!(shape.item(11), Item::DmNote);
        for place in 0..shape.len() {
            if let Some(row) = shape.row_of(place) {
                assert_eq!(shape.place_of(row), place);
            }
        }
        assert_eq!(shape.row_of(4), None);
        assert_eq!(shape.row_of(11), None);
    }

    #[test]
    fn windows_cover_the_screen_and_a_margin_in_steps() {
        // On screen: rows 300..330 of a section starting at 10 with 1,000 rows.
        let w = window_for(&(310..340), 10, 1_000);
        assert!(
            w.start() <= 300 - MARGIN && w.end() >= 330 + MARGIN,
            "{w:?}"
        );
        assert_eq!(w.start() % STEP, 0);
        assert!(w.len() <= RowWindow::MAX_ROWS);
        // Scrolled a few rows: the same window.
        assert_eq!(window_for(&(313..343), 10, 1_000), w);
        // A section above the screen keeps its last rows built; one below, its first.
        let above = window_for(&(500..530), 10, 100);
        assert_eq!(above.end().min(100), 100);
        let below = window_for(&(0..30), 400, 1_000);
        assert_eq!(below.start(), 0);
        assert!(below.len() >= MARGIN);
    }
}
