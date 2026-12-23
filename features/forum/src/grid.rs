//! The cards (docs/04 §9.8), as one virtual grid: the rows, two cards each in the reading width
//! and one in a compact window, are the items of a GPUI `list()`, which lays out only those on
//! screen and `list_overdraw` either side, however many posts are loaded.
//!
//! - **Built near the screen.** The model carries only the cards around those drawn
//!   (`Window::around`); one further away is a blank of a row's height until the list nears it.
//! - **Keys** (`kizuna_ui_kit::focus::grid`): one Tab stop; ↑ ↓ move a row, staying in their
//!   column, ← → a card, Home End to the ends, typing to a title. The card the keyboard lands on
//!   is scrolled into view, and is drawn even when the wheel took it off screen; without focus,
//!   Tab enters at the first card on screen.
//! - **Pages** go on the end near it: what is on screen stays where it is. A post made, moved or
//!   gone does not move it either, whichever card that is; at the very top the grid stays at the
//!   top.
//! - **A card's menu** (right-click, Shift+F10): Open post, Edit post… and Pin post, by what you
//!   may do.

use std::ops::Range;
use std::sync::Arc;

use gpui::{Context, FocusHandle, ListAlignment, ListOffset, ListState, MouseButton};
use gpui::{MouseDownEvent, Pixels, Point, list};
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::forum::{ChannelId, ForumArgs, ForumState, anchor, words};
use kizuna_session::rendered;
use kizuna_ui_kit::OpenContextMenu;
use kizuna_ui_kit::focus::{self, RovingList};
use kizuna_ui_kit::menu::{self as kit_menu, Menu};
use kizuna_ui_kit::overlay::{Kind, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::scroll::list_scrollbar;

use crate::card;
use crate::names::{BLANK_VIEW, CARD_VIEW};
use crate::screen::{ForumEvent, ForumScreen, feed};

/// The next page is asked for this many rows before the end.
const NEAR_END: usize = 2;
/// Layouts a card the keyboard went to gets to come fully on screen (its row is measured only
/// once it is laid out).
const REVEALS: u8 = 3;

/// The cards' list: where it is scrolled, what its rows hold and which card has the keys.
pub(crate) struct Grid {
    pub cards: RovingList,
    pub list: ListState,
    /// The model build the cards were keyed from.
    keyed: Option<u64>,
    /// The posts the rows hold, in order, and how many to a row.
    placed: Vec<ChannelId>,
    columns: usize,
    /// The row told to the list with the active card's focus, so it is drawn off screen too.
    active: Option<(usize, FocusHandle)>,
    /// About how tall a row is (those measured), and the width they were measured at.
    row_height: Pixels,
    measured_at: Option<Pixels>,
    /// A look at the layout is on its way ([`ForumScreen::laid_out`]).
    looking: bool,
    /// The card to bring fully on screen, the layouts it has had, and whether its menu opens
    /// then (Shift+F10).
    reveal: Option<(usize, u8, bool)>,
    /// Where the active card is drawn: Shift+F10 opens its menu under it.
    bounds: TriggerBounds,
}

impl Grid {
    pub fn new(cx: &mut App) -> Self {
        let theme = cx.theme();
        Self {
            list: ListState::new(0, ListAlignment::Top, theme.layout.list_overdraw),
            row_height: theme.size.row_nav * 4.0,
            cards: RovingList::new(Vec::new(), false, cx),
            keyed: None,
            placed: Vec::new(),
            columns: 1,
            active: None,
            measured_at: None,
            looking: false,
            reveal: None,
            bounds: TriggerBounds::new(),
        }
    }

    fn rows(&self) -> usize {
        self.placed.len().div_ceil(self.columns)
    }

    /// The rows now hold `posts`, `columns` to a row: those that changed are replaced, and what
    /// is on screen stays where it is.
    fn place(&mut self, posts: Vec<ChannelId>, columns: usize) {
        let columns = columns.max(1);
        if posts == self.placed && columns == self.columns {
            return;
        }
        let same = if columns == self.columns {
            let both = posts.iter().zip(&self.placed);
            both.take_while(|(new, old)| new == old).count()
        } else {
            0
        };
        // Whole rows alone are kept: a last row with room takes the next post.
        let head = if same == posts.len() && same == self.placed.len() {
            self.rows()
        } else {
            same / columns
        };
        let (top, old_rows) = (self.list.logical_scroll_top(), self.rows());
        let old_columns = self.columns;
        let on_screen = top.item_ix * old_columns..self.end().max(top.item_ix + 1) * old_columns;
        let stays = anchor(&self.placed, &posts, &on_screen);
        self.placed = posts;
        self.columns = columns;
        self.list
            .splice(head..old_rows, self.rows().saturating_sub(head));
        self.active = self.active.take().filter(|(row, _)| *row < head);
        self.hint();
        if head > top.item_ix {
            return;
        }
        // At the very top the grid stays there.
        if self.placed.is_empty() || (top.item_ix == 0 && top.offset_in_item <= Pixels::ZERO) {
            self.list.scroll_to(ListOffset::default());
            return;
        }
        // Else the first card on screen that didn't move stays where it is on screen, as many
        // rows down as it was; with none of them left, the same row does.
        let row = stays.map_or(top.item_ix, |(old, now)| {
            (now / columns).saturating_sub(old / old_columns - top.item_ix)
        });
        self.list.scroll_to(ListOffset {
            item_ix: row.min(self.rows() - 1),
            offset_in_item: top.offset_in_item,
        });
    }

    /// Rows not laid out yet count at about a row's height: the bar is near right, and a card
    /// far away is scrolled to without laying out those between.
    fn hint(&self) {
        let _hinted = self.list.clone().with_uniform_item_height(self.row_height);
    }

    /// Tells the list which row has the active card, with its focus.
    fn register(&mut self) {
        let now = (!self.cards.is_empty()).then(|| {
            let index = self.cards.active();
            (index / self.columns, self.cards.handle(index))
        });
        if now == self.active {
            return;
        }
        let (top, rows) = (self.list.logical_scroll_top(), self.rows());
        let before = self.active.take().filter(|(row, _)| *row < rows);
        if let Some((row, _)) = before {
            self.list.splice_focusable(row..row + 1, [None]);
        }
        if let Some((row, handle)) = now.clone().filter(|(row, _)| *row < rows) {
            self.list.splice_focusable(row..row + 1, [Some(handle)]);
        }
        self.active = now;
        self.hint();
        // Replacing the first row on screen would show it from its top.
        self.list.scroll_to(top);
    }

    /// The cards on screen, or about: from the first row there, as many as may fit.
    fn seen(&self) -> Range<usize> {
        let top = self.list.logical_scroll_top().item_ix;
        let height = f32::from(self.list.viewport_bounds().size.height);
        // A row is never less than a pixel tall.
        let row = f32::from(self.row_height).max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a screenful of rows
        let fit = (height / row).ceil().max(0.0) as usize;
        top * self.columns..(top + fit + 1) * self.columns
    }

    /// The first row under the screen's bottom edge, by the last layout.
    fn end(&self) -> usize {
        let bottom = self.list.viewport_bounds().bottom();
        let top = self.list.logical_scroll_top().item_ix;
        (top..self.rows())
            .find(|row| {
                self.list
                    .bounds_for_item(*row)
                    .is_none_or(|b| b.top() >= bottom)
            })
            .unwrap_or_else(|| self.rows())
    }

    /// Whether `row` was laid out whole on screen (or as much of it as fits).
    fn shown(&self, row: usize) -> bool {
        let view = self.list.viewport_bounds();
        self.list.bounds_for_item(row).is_some_and(|b| {
            b.top() >= view.top() && (b.bottom() <= view.bottom() || b.top() == view.top())
        })
    }

    /// The first card on screen and where its row starts there.
    pub fn first_on_screen(&self) -> Option<(ChannelId, Pixels)> {
        let row = self.list.logical_scroll_top().item_ix;
        let top = self.list.bounds_for_item(row)?.top();
        let post = self.placed.get(row * self.columns)?;
        Some((*post, top - self.list.viewport_bounds().top()))
    }

    /// Whether card `index`'s row is fully on screen.
    pub fn card_shown(&self, index: usize) -> bool {
        self.shown(index / self.columns)
    }

    /// The rows' height by those just laid out; true when the width they were measured at
    /// changed (GPUI forgets every height then, and the hints).
    fn measure(&mut self) -> bool {
        let width = self.list.viewport_bounds().size.width;
        if self.measured_at == Some(width) {
            return false;
        }
        let top = self.list.logical_scroll_top().item_ix;
        let heights: Vec<f32> = (top..self.end())
            .filter_map(|row| self.list.bounds_for_item(row))
            .map(|b| f32::from(b.size.height))
            .collect();
        let Ok(count) = u16::try_from(heights.len()) else {
            return false;
        };
        if count == 0 {
            return false;
        }
        self.measured_at = Some(width);
        self.row_height = Pixels::from(heights.iter().sum::<f32>() / f32::from(count));
        true
    }
}

fn cards(screen: &mut ForumScreen) -> &mut RovingList {
    &mut screen.grid.cards
}

impl ForumScreen {
    /// The cards' keys (their posts; type-ahead matches the titles) when the model was rebuilt,
    /// and the rows they stand in; a Tab stop for each tag.
    pub(crate) fn place_cards(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.grid.cards.sync(window);
        let class = SizeClass::from_width(window.viewport_size().width, &cx.theme().layout);
        let columns = if class == SizeClass::Compact { 1 } else { 2 };
        self.follow_scroll(cx);
        let builds = self.feed.memo().builds();
        if self.grid.keyed != Some(builds) || self.grid.columns != columns {
            self.grid.keyed = Some(builds);
            let model = self.feed.model();
            let tags = model.tags.len();
            let ready = model.state == ForumState::Ready;
            let forum = self.forum();
            let posts = self.session.read(cx).engine().forums().posts(forum);
            let posts = if ready { posts } else { &[] };
            let ids: Vec<ChannelId> = posts.iter().map(|p| p.thread.id).collect();
            let keys = ids.iter().map(|id| id.to_string().into()).collect();
            let titles = posts.iter().map(|p| p.title.clone().into()).collect();
            self.grid.cards.set_keyed(keys, titles, cx);
            self.grid.place(ids, columns);
            self.follow_scroll(cx);
            self.grid.keyed = Some(self.feed.memo().builds());
            while self.tag_stops.len() < tags {
                let stop = cx.focus_handle().tab_stop(true);
                self.tag_stops.push(stop);
            }
        }
        // Tab goes to the active card, so it is one of those drawn: scrolled away without focus,
        // the first one on screen takes its place.
        if self.grid.cards.focused(window).is_none() {
            let top = self.grid.list.logical_scroll_top().item_ix;
            let row = self.grid.cards.active() / self.grid.columns;
            if !(top..self.grid.end().max(top + 1)).contains(&row) {
                self.grid.cards.select(top * self.grid.columns);
            }
        }
        self.grid.register();
    }

    /// Builds the cards around those on screen: the model's window follows the scroll.
    fn follow_scroll(&mut self, cx: &mut Context<Self>) {
        let window = ListWindow::around(&self.grid.seen(), self.grid.placed.len());
        let args = self.feed.memo().args();
        if args.window != window {
            let args = ForumArgs {
                window,
                ..args.clone()
            };
            self.feed.set_args(args, feed, cx);
        }
    }

    /// After a layout: the window follows where the list is; the next page is asked for as its
    /// end nears (or nothing fills the screen yet); a card the keyboard went to is brought
    /// fully on screen, its menu opening then if Shift+F10 asked for it.
    fn laid_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.grid.looking = false;
        self.follow_scroll(cx);
        if self.grid.measure() {
            self.grid.hint();
            cx.notify();
        }
        if self.grid.end() + NEAR_END >= self.grid.rows() {
            self.more(cx);
        }
        let Some((index, layouts, menu)) = self.grid.reveal.take() else {
            return;
        };
        let row = index / self.grid.columns;
        let built = self.feed.model().cards.get(index).is_some();
        if built && self.grid.shown(row) {
            if menu && self.grid.cards.focused(window) == Some(index) {
                self.open_menu(index, None, window, cx);
            }
        } else if layouts < REVEALS && index < self.grid.placed.len() {
            self.grid.list.scroll_to_reveal_item(row);
            self.grid.reveal = Some((index, layouts + 1, menu));
            cx.notify();
        }
    }

    /// The keyboard moved to card `index`: it scrolls into view.
    fn moved(&mut self, index: usize, _: &mut Window, _: &mut Context<Self>) {
        self.grid
            .list
            .scroll_to_reveal_item(index / self.grid.columns);
        self.grid.reveal = Some((index, 0, false));
    }

    /// Shift+F10: the focused card's menu, once the card is on screen.
    fn menu_by_key(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(index) = self.grid.cards.focused(window) {
            self.grid
                .list
                .scroll_to_reveal_item(index / self.grid.columns);
            self.grid.reveal = Some((index, 0, true));
            cx.notify();
        }
    }

    /// Card `index`'s menu, at `at` (the pointer) or under the card.
    fn open_menu(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(post) = self.feed.model().cards.get(index) else {
            return;
        };
        let name = format!("{}: {}", words::POST_ACTIONS, post.title);
        let entries = card::menu(post, &self.dialogs, &cx.weak_entity());
        let place = match at {
            Some(at) => kit_menu::at_pointer(at),
            None => kit_menu::below(self.grid.bounds.get()),
        };
        self.menu.open(
            Kind::Menu,
            |screen: &mut Self| &mut screen.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx).context(),
            window,
            cx,
        );
    }

    /// Row `row` of the list, drawn (the list's callback).
    fn row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.grid.looking {
            self.grid.looking = true;
            cx.defer_in(window, Self::laid_out);
        }
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let columns = self.grid.columns;
        let total = self.grid.placed.len();
        let first = row * columns;
        let cards: Vec<AnyElement> = (first..total.min(first + columns))
            .map(|i| self.card(i, columns, window, cx))
            .collect();
        div()
            .w_full()
            .px(s.s3)
            .when(row == 0, |el| el.pt(s.s3))
            .when(row + 1 == self.grid.rows(), |el| el.pb(s.s3))
            .child(
                div()
                    .w_full()
                    .max_w(theme.layout.reading_max)
                    .mx_auto()
                    .flex()
                    .children(cards),
            )
            .into_any_element()
    }

    /// Card `i`, with its menu; a blank of a row's height while it isn't built, which keeps
    /// focus if it has it.
    fn card(
        &self,
        i: usize,
        columns: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let handle = self.grid.cards.handle(i);
        let Some(post) = self.feed.model().cards.get(i) else {
            rendered(BLANK_VIEW, cx);
            let blank = card::share(columns, cx).h(self.grid.row_height);
            return if handle.is_focused(window) {
                blank.track_focus(&handle).into_any_element()
            } else {
                blank.into_any_element()
            };
        };
        rendered(CARD_VIEW, cx);
        let open = post.open;
        let on_open = cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.emit(ForumEvent::Open(open));
        });
        let active = i == self.grid.cards.active();
        let at = (i, self.grid.placed.len(), columns);
        card::item(at, post, &handle, on_open, cx)
            .relative()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |screen, e: &MouseDownEvent, window, cx| {
                    screen.open_menu(i, Some(e.position), window, cx);
                    cx.stop_propagation();
                }),
            )
            .children(active.then(|| self.grid.bounds.track()))
            .into_any_element()
    }

    /// The cards, a grid that scrolls with its bar over its right edge, and its end under it.
    pub(crate) fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let (s, l) = (&theme.space, &theme.layout);
        let rows = list(
            self.grid.list.clone(),
            cx.processor(|screen: &mut Self, row, window, cx| screen.row(row, window, cx)),
        )
        .size_full();
        let grid = focus::grid(
            div()
                .id("forum-list")
                .role(Role::List)
                .aria_label(SharedString::new_static(words::POSTS))
                .relative()
                .flex_1()
                .min_h_0()
                .w_full(),
            self.grid.columns,
            cards,
            Self::moved,
            cx,
        )
        .on_action(cx.listener(|screen, _: &OpenContextMenu, window, cx| {
            screen.menu_by_key(window, cx);
        }))
        .child(rows)
        .child(list_scrollbar("forum-bar", &self.grid.list));
        let footer = self.footer(cx);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(grid)
            .children(footer.map(|f| {
                div()
                    .flex_none()
                    .w_full()
                    .max_w(l.reading_max)
                    .mx_auto()
                    .px(s.s4)
                    .pb(s.s4)
                    .child(f)
            }))
            .into_any_element()
    }
}
