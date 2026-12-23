//! The inbox's rows as one virtual list (G63; docs/04 §9.11): GPUI's `list()` lays out only the
//! rows on screen, the model carries only those near them (`Window::around`), and one further
//! away is a blank of a row's height until the list nears it. So the inbox reaches past its
//! first 200 notifications, to as many as are held (`INBOX_MAX`), at the cost of a screenful.
//!
//! - **One Tab stop, every row.** The roving list has an item for every notification, known by
//!   its id, so focus stays on a row as others come and go. The list is told each row's handle,
//!   so the focused row is drawn even scrolled out of view.
//! - **Keys**: ↑ ↓ Home End, and typing a name goes to its next row (as in the sample; of the
//!   rows built). The row the keyboard lands on is scrolled into view.
//! - **Pages** ([`InboxScreen::near_end`]) are asked for as the end nears, one request each, never
//!   again after a failure but by Try again; what is on screen stays where it is, and so it does
//!   when a notification arrives, except at the very top, where the new one shows.

use std::ops::Range;

use gpui::{Context, FocusHandle, ListAlignment, ListOffset, ListState, Pixels, Window, px};
use kizuna_client_core::backend::NotificationId;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::inbox::{InboxModel, InboxState};
use kizuna_session::rendered;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::list_scrollbar;

use crate::names::ROW_VIEW;
use crate::screen::{InboxScreen, feed};
use crate::{INBOX_LIST, rows};

/// The next page is asked for this many rows before the end.
const NEAR_END: usize = 12;

/// The rows, as GPUI lays them out.
pub(crate) struct InboxList {
    /// The rows' roving focus.
    pub(crate) rows: RovingList,
    state: ListState,
    /// The notifications listed, and the store's revision they were read at.
    ids: Vec<NotificationId>,
    revision: Option<u64>,
    /// The model build the rows were last named from.
    named: Option<u64>,
    /// The list's width when its rows were last given a height, and whether a check after this
    /// layout is on its way.
    hinted_width: Option<Pixels>,
    looking: bool,
    /// The revision whose end asked for the next page: asked once per page.
    asked_at: Option<u64>,
    /// The row the keyboard last moved to.
    focus_drawn: Option<usize>,
}

impl InboxList {
    pub(crate) fn new(cx: &mut Context<InboxScreen>) -> Self {
        let overdraw = cx.theme().layout.list_overdraw;
        Self {
            rows: RovingList::new(Vec::new(), false, cx),
            state: ListState::new(0, ListAlignment::Top, overdraw),
            ids: Vec::new(),
            revision: None,
            named: None,
            hinted_width: None,
            looking: false,
            asked_at: None,
            focus_drawn: None,
        }
    }

    /// Another filter's rows: from the top, its pages to be asked for.
    pub(crate) fn start_again(&mut self) {
        self.asked_at = None;
        self.state.scroll_to(ListOffset::default());
    }

    /// The notification whose row has focus.
    pub(crate) fn focused(&self, window: &Window) -> Option<NotificationId> {
        self.ids.get(self.rows.focused(window)?).copied()
    }

    /// The rows on screen (from the last layout), at `row`'s height each.
    fn seen(&self, row: Pixels) -> Range<usize> {
        let top = self.state.logical_scroll_top().item_ix;
        let height = self.state.viewport_bounds().size.height;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a screenful of rows
        let fit = (height / row).ceil().max(0.0) as usize;
        top..top + fit + 1
    }

    /// The list told of its rows' handles where they changed, what is on screen staying where
    /// it is.
    fn register(&mut self, old: &[NotificationId], row: Pixels) {
        let new = &self.ids;
        let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(new[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (gone, came) = (head..old.len() - tail, head..new.len() - tail);
        if gone.is_empty() && came.is_empty() {
            return;
        }
        let top = self.state.logical_scroll_top();
        let handles: Vec<Option<FocusHandle>> =
            came.clone().map(|i| Some(self.rows.handle(i))).collect();
        self.state.splice_focusable(gone.clone(), handles);
        self.hint(row);
        let at_top = top.item_ix == 0 && top.offset_in_item <= px(0.);
        let item_ix = if at_top {
            0
        } else if top.item_ix >= gone.end {
            top.item_ix - gone.len() + came.len()
        } else {
            top.item_ix.min(self.ids.len().saturating_sub(1))
        };
        self.state.scroll_to(ListOffset {
            item_ix,
            offset_in_item: top.offset_in_item,
        });
    }

    /// Rows not laid out yet count at a row's height: the bar is near right.
    fn hint(&self, row: Pixels) {
        let _hinted = self.state.clone().with_uniform_item_height(row);
    }
}

/// About a tall row's height: two lines of text and the row's padding.
fn row_height(cx: &App) -> Pixels {
    let theme = cx.theme();
    theme.text.body.line_height + theme.text.small.line_height + theme.space.s2 * 2.
}

fn rows_of(screen: &mut InboxScreen) -> &mut RovingList {
    &mut screen.list.rows
}

impl InboxScreen {
    /// The list follows the notifications held (once per change of them) and the names the
    /// model has built.
    pub(crate) fn relist(&mut self, cx: &mut Context<Self>) {
        let build = self.feed.memo().builds();
        let (revision, ids) = {
            let store = self.session.read(cx).engine().notifications();
            let revision = store.revision();
            let same = self.list.revision == Some(revision);
            if same && self.list.named == Some(build) {
                return;
            }
            let ids = (!same).then(|| store.rows().iter().map(|n| n.id).collect());
            (revision, ids)
        };
        self.list.named = Some(build);
        self.list.revision = Some(revision);
        let old = ids.map(|ids| std::mem::replace(&mut self.list.ids, ids));
        let model = &self.feed.model().rows;
        let (keys, labels) = self
            .list
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let name = model.get(i).filter(|r| r.id == *id);
                let name = name.map(|r| SharedString::from(r.label.clone()));
                (SharedString::from(id.to_string()), name.unwrap_or_default())
            })
            .unzip();
        self.list.rows.set_keyed(keys, labels, cx);
        if let Some(old) = old {
            self.list.register(&old, row_height(cx));
        }
    }

    /// The model's rows follow the scroll. In `render`, before the list lays out, and after the
    /// layout as a check.
    fn follow_scroll(&mut self, cx: &mut Context<Self>) {
        let window = ListWindow::around(&self.list.seen(row_height(cx)), self.list.ids.len());
        if self.feed.memo().args().window != window {
            let mut args = self.feed.memo().args().clone();
            args.window = window;
            self.feed.set_args(args, feed, cx);
        }
    }

    /// The row the keyboard went to is scrolled into view. The wheel moves no focus, so it
    /// scrolls freely.
    fn follow_focus(&mut self, window: &Window) {
        self.list.rows.sync(window);
        let focused = self.list.rows.focused(window);
        if focused != self.list.focus_drawn {
            self.list.focus_drawn = focused;
            if let Some(row) = focused {
                self.list.state.scroll_to_reveal_item(row);
            }
        }
    }

    /// After a layout: the model follows where the list is, rows not drawn yet are given their
    /// height again if its width changed (GPUI forgets them), and the next page is asked for
    /// near the end.
    fn laid_out(&mut self, cx: &mut Context<Self>) {
        self.list.looking = false;
        self.follow_scroll(cx);
        let width = self.list.state.viewport_bounds().size.width;
        if self.list.hinted_width != Some(width) {
            self.list.hinted_width = Some(width);
            self.list.hint(row_height(cx));
            cx.notify();
        }
        self.near_end(cx);
    }

    /// Asks for the next page when the list shows nearly its last rows (or they don't fill it):
    /// once per page, not while one is on its way, and after a failure only by Try again.
    fn near_end(&mut self, cx: &mut Context<Self>) {
        let (may, revision) = {
            let store = self.session.read(cx).engine().notifications();
            // (Also none while the last failed: the person asks again.)
            let may = store.next_page().is_some() && store.error().is_none();
            (may, store.revision())
        };
        let end = self.list.seen(row_height(cx)).end;
        if may && end + NEAR_END >= self.list.ids.len() && self.list.asked_at != Some(revision) {
            self.list.asked_at = Some(revision);
            self.more(cx);
        }
    }

    /// The rows, in the list's one Tab stop.
    pub(crate) fn rows(
        &mut self,
        model: &InboxModel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        debug_assert_eq!(model.state, InboxState::Ready);
        self.follow_focus(window);
        self.follow_scroll(cx);
        self.relist(cx);
        let rows = gpui::list(
            self.list.state.clone(),
            cx.processor(|screen: &mut Self, index, window, cx| screen.item(index, window, cx)),
        )
        .size_full();
        let body = focus::roving(
            div()
                .id("inbox-list")
                .role(Role::List)
                .aria_label(SharedString::from(model.a11y_label.clone()))
                .relative()
                .size_full(),
            Axis::Vertical,
            rows_of,
            |_, _, _, _| {},
            cx,
        );
        div()
            .key_context(INBOX_LIST)
            .size_full()
            .child(
                body.child(rows)
                    .child(list_scrollbar("inbox-scrollbar", &self.list.state)),
            )
            .into_any_element()
    }

    /// Row `index`, drawn (the list's callback): blank until it is built.
    fn item(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        rendered(ROW_VIEW, cx);
        if !self.list.looking {
            self.list.looking = true;
            cx.defer_in(window, |screen, _, cx| screen.laid_out(cx));
        }
        if index >= self.list.rows.len() {
            return div().into_any_element();
        }
        let handle = self.list.rows.handle(index);
        let id = self.list.ids.get(index).copied();
        let built = self.feed.model().rows.get(index);
        let inner = if let Some(row) = built.filter(|r| Some(r.id) == id) {
            rows::row(row, &handle, cx.weak_entity()).into_any_element()
        } else {
            let blank = div().w_full().h(row_height(cx));
            if handle.is_focused(window) {
                blank.track_focus(&handle).into_any_element()
            } else {
                blank.into_any_element()
            }
        };
        div()
            .w_full()
            .px(cx.theme().space.s2)
            .child(inner)
            .into_any_element()
    }
}
