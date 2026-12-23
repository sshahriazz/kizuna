//! The sidebar's rows as one virtual tree (docs/04 §9.5 "Sidebar", the gap audit's G146): the
//! shortcuts, the channels (with their note), Direct messages and the DMs are the items of one
//! GPUI `list()`, which lays out only the rows on screen and `list_overdraw` either side,
//! however long the lists are. The DMs' note (loading, a failure) is no tree item: it follows
//! the tree, a polite live status ([`Sidebar::dm_note`]).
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
        self.dm_start() + self.dms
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
        } else {
            Item::Dm(place - self.dm_start())
        }
    }

    /// The roving row of the item at `place` (none for a note).
    pub const fn row_of(self, place: usize) -> Option<usize> {
        match self.item(place) {
            Item::ChannelNote => None,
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
        let place_before = self.labelled.map(|(_, _, place)| place);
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
        // The open channel far from the rows built: the list knows its place. A DM scrolled
        // away keeps its place. So F6 still lands on it (and scrolls it back into view).
        let open_channel = match (open, self.place, model) {
            (None, Some(Place::Channel(channel)), Some(m)) => {
                let engine = self.session.read(cx).engine();
                kizuna_client_view::channel_list::channel_row(engine, m.workspace, channel)
                    .map(|row| SHORTCUTS.len() + row)
            }
            _ => None,
        };
        let open = open.or(open_channel).or_else(|| {
            let kept = self.open?;
            let unbuilt = keys
                .get(kept)
                .is_some_and(|k| k.starts_with("channel-row:") || k.starts_with("dm-row:"));
            (place_before == Some(self.place) && unbuilt).then_some(kept)
        });
        self.rows.set_keyed(keys, labels, cx);
        self.open = open;
        self.register(shape, cx);
    }

    /// Tells the list each item's focus handle where one changed (and gives the new items a
    /// row's height until they are drawn), keeping what is on screen where it is.
    fn register(&mut self, shape: Shape, cx: &App) {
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
        self.hint(cx);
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

    /// Rows not drawn yet count at a row's height (a row and its gap): the scrollbar is near
    /// right, and a row far away is scrolled to, without laying out rows off screen. Rows
    /// already measured keep their heights.
    fn hint(&self, cx: &App) {
        let theme = cx.theme();
        let _hinted = self
            .list
            .clone()
            .with_uniform_item_height(theme.size.row_nav + theme.space.s0_5);
    }

    /// After a layout (deferred): the windows follow what was drawn, a check of `render`'s
    /// ([`Sidebar::follow_scroll`]); and GPUI forgets every height and hint when the list's
    /// width changes (and on its first layout), so the rows are hinted again then, and drawn
    /// once more.
    /// A menu Shift+F10 asked for on a row then off screen or not built opens now, under the
    /// row as it was laid out ([`Sidebar::menu_by_key`]).
    fn after_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hint_check = false;
        self.follow_scroll(cx);
        self.open_revealed_menu(window, cx);
        let width = self.list.viewport_bounds().size.width;
        if self.hinted_width != Some(width) {
            self.hinted_width = Some(width);
            self.hint(cx);
            cx.notify();
        }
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

    /// Builds the rows around those on screen: the windows follow the scroll. In `render`,
    /// before the list lays out (where it is scrolled to now), and after the layout as a check
    /// (a model rebuilt redraws the sidebar, only when a window moved: once per [`STEP`]).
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
        kizuna_session::rendered(crate::shell::names::SIDEBAR_ROW_VIEW, cx);
        if !self.hint_check {
            self.hint_check = true;
            cx.defer_in(window, Self::after_layout);
        }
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
        };
        // The gaps the column had: `space-2` above the shortcuts, `space-3` above the tree's
        // first row, `space-0-5` between rows, `space-2` under the last.
        let top = if place == 0 {
            s.s2
        } else if place == SHORTCUTS.len() {
            s.s3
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

    /// The DMs' note, under the tree (not in it: only rows are the tree's).
    pub(super) fn dm_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let note = self.dms.model().note.clone()?;
        Some(rows::note(&note, NoteOf::Dms, &self.dm_retry, cx))
    }

    /// A blank of a row's height for row `row` not built yet; it keeps its focus if it has it.
    fn blank(&self, row: usize, window: &Window, cx: &App) -> AnyElement {
        kizuna_session::rendered(crate::shell::names::SIDEBAR_BLANK_VIEW, cx);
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
        // Only this row (and one flag) is copied, never the model.
        let built = self.channels.as_ref().and_then(|f| {
            let model = f.model();
            model
                .rows
                .get(i)
                .map(|row| (row.clone(), model.may_create_channels))
        });
        let Some((row, may_create)) = built else {
            return self.blank(row_index, window, cx);
        };
        let handle = self.rows.handle(row_index);
        let row = match &row {
            ChannelListRow::Category(c) => rows::category(c, i, may_create, &handle, cx),
            ChannelListRow::Channel(c) => {
                let selected = self.place == Some(Place::Channel(c.id));
                rows::channel(c, i, selected, &handle, cx)
            }
        };
        if self.row_bounds.len() <= i {
            self.row_bounds.resize_with(i + 1, TriggerBounds::new);
        }
        let bounds = self.row_bounds[i].track();
        // Shift+F10 is the tree's ([`Sidebar::menu_by_key`]): a blank row has it too.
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
mod tests;
