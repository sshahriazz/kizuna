//! What the search overlay shows while its field is empty (docs/04 §9.9 "Search overlay"): the
//! recent searches, each a button that searches its words again, and how searching works.

use std::rc::Rc;

use gpui::{
    App, Context, FocusHandle, InteractiveElement as _, ParentElement as _, Styled as _, Window,
};
use kizuna_client_view::search::words;
use kizuna_ui_kit::heading::{SectionKind, section};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowKind, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::muted;

use crate::search_view::SearchView;

impl SearchView {
    /// The recent searches, or how searching works, while the field is empty.
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let recent = self
            .session
            .read(cx)
            .engine()
            .recent_searches()
            .list()
            .to_vec();
        while self.recent.len() < recent.len() {
            self.recent.push(cx.focus_handle().tab_stop(true));
        }
        let this = cx.weak_entity();
        start(
            &recent,
            &self.recent,
            cx.theme(),
            move |words, window, cx| {
                let _ = this.update(cx, |v, cx| {
                    v.say_and_search(words, window, cx);
                    v.remember(cx);
                });
            },
        )
    }
}

/// The recent searches (`recent`, newest first, each a Tab stop of `stops`; none: only the tip)
/// over the tip; pressing one hands its words to `search`.
fn start(
    recent: &[String],
    stops: &[FocusHandle],
    theme: &Theme,
    search: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let search = Rc::new(search);
    let rows: Vec<_> = recent
        .iter()
        .zip(stops)
        .enumerate()
        .map(|(i, (words, focus))| {
            let (search, words) = (Rc::clone(&search), words.clone());
            list_item(("recent-search", i), words.clone())
                .kind(RowKind::Line)
                .icon(Icon::History)
                .focusable(focus)
                .on_click(move |_, window, cx| search(&words, window, cx))
        })
        .collect();
    let recent = (!rows.is_empty()).then(|| {
        section("recent-searches", words::RECENT_SEARCHES)
            .kind(SectionKind::Label)
            .over_rows()
            .children(rows)
    });
    div()
        .id("search-start")
        .flex()
        .flex_col()
        .gap(theme.space.s4)
        .children(recent)
        .child(muted(words::SEARCH_TIP))
        .into_any_element()
}
