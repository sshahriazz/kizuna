//! Search as you type (docs/04 §7.2.1 `delay-search`): a field that asks the server waits for
//! a pause in the typing before it sends, so a word typed is one search, not one per letter.
//!
//! The owner keeps a [`Debounce`] beside its field and calls [`Debounce::restart`] on each
//! change: once `delay-search` passes with no other change, the search runs. Enter sends at
//! once ([`Debounce::cancel`], then the search). While the answer is on its way the owner keeps
//! the results it already shows (never a skeleton for a new query), and the field says it is
//! waiting with [`TextField::search_sent`](super::TextField::search_sent).
//!
//! The pause is input timing, not motion: reduce motion and the tests' zeroed motion keep it,
//! so a test types as a person does and moves the clock on (`advance_clock`) to send.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, Task};

use crate::ActiveTheme as _;

/// The pause before a search is sent. Make one per field with [`Debounce::default`].
#[derive(Default)]
pub struct Debounce {
    wait: Option<Task<()>>,
    /// The wait is still running (cleared as it ends, run or dropped).
    waiting: Rc<Cell<bool>>,
}

impl Debounce {
    /// Starts the wait again: once `delay-search` passes with no other call, `then` runs on
    /// the owner. A wait already running is dropped (its search never goes).
    pub fn restart<V: 'static>(
        &mut self,
        cx: &mut Context<V>,
        then: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) {
        let delay = cx.theme().motion.delay.search;
        let waiting = Rc::new(Cell::new(true));
        self.waiting.set(false);
        self.waiting = Rc::clone(&waiting);
        self.wait = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(delay).await;
            waiting.set(false);
            let _ = owner.update(cx, then);
        }));
    }

    /// Drops the wait: its search never goes (Enter sent it already, or the field went).
    pub fn cancel(&mut self) {
        self.waiting.set(false);
        self.wait = None;
    }

    /// Whether a search is waiting for the pause.
    #[must_use]
    pub fn waiting(&self) -> bool {
        self.waiting.get()
    }
}
