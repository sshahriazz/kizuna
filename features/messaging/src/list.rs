//! The screen's virtual list and how it draws each row: a model row from the row cache through
//! its own view (each row cached on its own, keeping its motion), a row outside the model's
//! window as a blank of the list's estimate until the window moves there, and in a thread's
//! replies the start of the replies as the thread's head (the root leading the divider "12
//! replies", [`ChannelScreen::thread_head`]).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, SharedString, Styled as _, WeakEntity, div};
use kizuna_client_view::ChannelView;
use kizuna_client_view::channel::{ChannelRow, Edge};
use kizuna_session::rendered;
use kizuna_ui_kit::virtual_list::{Row, VirtualList, drawing};

use crate::frame::Frame;
use crate::names::BLANK_ROW;
use crate::rows::{self, Acts, RowCache, RowViews};
use crate::screen::ChannelScreen;

/// What the list's rows share with the screen as they draw.
pub(crate) struct Shared {
    pub view: Rc<RefCell<ChannelView>>,
    pub frame: Rc<Frame>,
    pub cache: Rc<RefCell<RowCache>>,
    pub views: Rc<RefCell<RowViews>>,
    pub acts: Acts,
    /// The render count each row laid out adds to.
    pub counted: &'static str,
    /// A thread's replies: the screen, which draws their head.
    pub thread: Option<WeakEntity<ChannelScreen>>,
}

/// The list named `label`, its rows drawn from `shared`.
pub(crate) fn make(
    shared: Shared,
    label: SharedString,
    cx: &mut Context<ChannelScreen>,
) -> Entity<VirtualList> {
    let Shared {
        view,
        frame,
        cache,
        views,
        acts,
        counted,
        thread,
    } = shared;
    cx.new(|cx| {
        VirtualList::new(
            label,
            0,
            0,
            move |position, window, cx| {
                // Counted once per row laid out: the list redrew.
                rendered(counted, cx);
                acts.after_frame(cx);
                let (prepared, head) = {
                    let view = view.borrow();
                    let row = position
                        .checked_sub(frame.before.get())
                        .and_then(|i| view.model().rows.get(i));
                    let head = matches!(row, Some(ChannelRow::Top(top)) if top.edge == Edge::Start);
                    let prepared = row.map(|row| (row.key(), cache.borrow_mut().get(row)));
                    (prepared, head)
                };
                if let Some(screen) = thread.as_ref().filter(|_| head)
                    && let Ok(row) = screen.update(cx, |screen, cx| screen.thread_head(window, cx))
                {
                    return row;
                }
                match prepared {
                    Some((key, prepared)) => {
                        let shown = drawing().unwrap_or_default();
                        let (label, space) = rows::meta(&prepared, cx);
                        let mut views = views.borrow_mut();
                        let row = views.view(key, &prepared, shown, &acts, cx);
                        let element = views.element(&row, window, cx);
                        Row::new(label, element).space_before(space)
                    }
                    None => {
                        // Outside the model's window: the screen moves it here after this
                        // frame; until then it holds the place of a row.
                        rendered(BLANK_ROW, cx);
                        frame.missed.borrow_mut().insert(position);
                        Row::new(SharedString::default(), div().h(frame.estimate.get()))
                    }
                }
            },
            cx,
        )
    })
}
