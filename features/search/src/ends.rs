//! Under the results: Clear filters when the filters left nothing, and More results while the
//! server has another page. Each is a Tab stop; one that goes while it has focus gives it back
//! to the field.

use gpui::{Context, FocusHandle, Window};
use kizuna_client_view::search::{filters, words};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::prelude::*;

use crate::search_view::SearchView;

/// Their Tab stops.
pub(crate) struct Ends {
    clear: FocusHandle,
    more: FocusHandle,
}

impl Ends {
    pub fn new(cx: &App) -> Self {
        let stop = || cx.focus_handle().tab_stop(true);
        Self {
            clear: stop(),
            more: stop(),
        }
    }
}

impl SearchView {
    /// Clear filters (when the search found `nothing`) and More results, those that show.
    pub(crate) fn ends(
        &self,
        nothing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<Button>, Option<Button>) {
        let clear = nothing && filters::any_on(self.search.text());
        let more = self.search.has_more() && !self.search.hits().is_empty();
        let Ends {
            clear: on_clear,
            more: on_more,
        } = &self.ends;
        if (!clear && on_clear.is_focused(window)) || (!more && on_more.is_focused(window)) {
            window.focus(&self.field_focus(cx), cx);
        }
        let clear = clear.then(|| {
            button("search-clear", words::CLEAR_FILTERS)
                .variant(ButtonStyle::Secondary)
                .focusable(on_clear)
                .on_click(cx.listener(|v: &mut Self, _, window, cx| v.clear_filters(window, cx)))
        });
        let more = more.then(|| {
            button("search-more", words::MORE_RESULTS)
                .variant(ButtonStyle::Secondary)
                .loading(self.search.waiting())
                .focusable(on_more)
                .on_click(cx.listener(|v: &mut Self, _, _, cx| v.more_results(cx)))
        });
        (clear, more)
    }
}
