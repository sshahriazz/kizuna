//! The grid's parts: the bar over it (the tag filters, the sort and New post, the sample's
//! order), the cards (two to a row in the reading width, one in a compact window), and the
//! list's end (the next page coming, or failed with Try again).

use std::sync::Arc;

use gpui::{Context, ScrollEvent};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::forum::words;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::focus::{self, Axis};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::scroll::scrollbar;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::muted;

use crate::card;
use crate::screen::{ForumEvent, ForumScreen};

/// The next page is asked for this many cards before the end.
const NEAR_END: usize = 4;

fn cards(screen: &mut ForumScreen) -> &mut kizuna_ui_kit::focus::RovingList {
    &mut screen.cards
}

impl ForumScreen {
    /// The bar over the grid: the forum's tags as filter chips (a group, when it has tags),
    /// then the sort and New post at its end.
    pub(crate) fn bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let model = self.feed.model();
        let me = cx.weak_entity();
        let chips: Vec<AnyElement> = model
            .tags
            .iter()
            .zip(&self.tag_stops)
            .enumerate()
            .map(|(i, (tag, stop))| {
                let (id, me) = (tag.id, me.clone());
                let chip = filter_chip(("forum-tag", i), tag.name.clone())
                    .toggle_state(tag.on)
                    .focusable(stop)
                    .on_toggle(move |_, _, cx| {
                        let _ = me.update(cx, |screen, cx| screen.toggle_tag(id, cx));
                    });
                let chip = if tag.emoji.is_empty() {
                    chip
                } else {
                    chip.emoji(tag.emoji.clone())
                };
                chip.into_any_element()
            })
            .collect();
        let filters = (!chips.is_empty()).then(|| {
            div()
                .id("forum-tags")
                .role(Role::Group)
                .aria_label(SharedString::new_static(words::FILTER))
                .flex()
                .flex_wrap()
                .gap(s.s1_5)
                .children(chips)
        });
        let sort = select(
            "forum-sort",
            words::SORT,
            words::SORTS.iter().map(|s| option(words::sort_label(*s))),
        )
        .value(Some(model.sort))
        .focusable(&self.sort)
        .on_change(move |i, _, cx| {
            if let Some(sort) = words::SORTS.get(i).copied() {
                let _ = me.update(cx, |screen, cx| screen.set_sort(sort, cx));
            }
        });
        let new_post = button("forum-new-post", words::NEW_POST)
            .variant(ButtonStyle::Primary)
            .icon(Icon::Plus)
            .focusable(&self.new_post)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ForumEvent::NewPost)));
        div()
            .flex_none()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s.s2)
            .px(s.s4)
            .py(s.s3)
            .border_b(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .children(filters)
            .child(div().flex_1())
            .child(sort)
            .child(new_post)
    }

    /// The wheel moved the grid: near its end, the next page.
    fn scrolled(&mut self, cx: &mut Context<Self>) {
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left <= cx.theme().layout.panel {
            self.more(cx);
        }
    }

    /// The keyboard moved to card `index`: it scrolls into view; near the end, the next page.
    fn moved(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(index);
        if index + NEAR_END >= self.cards.len() {
            self.more(cx);
        }
    }

    /// The list's end: the next page coming, or it failed with Try again (that page again);
    /// or the first page, asked again after reconnecting, failed (Try again asks again).
    fn footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.feed.model();
        if model.loading_more {
            return Some(
                div()
                    .child(muted(words::LOADING_MORE).readable("forum-loading-more"))
                    .into_any_element(),
            );
        }
        let screen = cx.weak_entity();
        if model.more_failed {
            let forum = self.forum();
            return Some(
                inline_error("forum-more-failed", words::MORE_FAILED)
                    .on_retry(move |_, _, cx| {
                        let _ = screen.update(cx, |screen, cx| {
                            screen.intent(ConversationIntent::FetchMoreForumPosts { forum }, cx);
                        });
                    })
                    .into_any_element(),
            );
        }
        // The first page asked again (after reconnecting) failed: the cards stay as they were.
        model.refresh_failed.then(|| {
            inline_error("forum-refresh-failed", words::REFRESH_FAILED)
                .on_retry(move |_, _, cx| {
                    let _ = screen.update(cx, |screen, cx| screen.retry_first(cx));
                })
                .into_any_element()
        })
    }

    /// The cards, a grid that scrolls with its bar over its right edge.
    pub(crate) fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let (s, l) = (&theme.space, &theme.layout);
        let class = SizeClass::from_width(window.viewport_size().width, l);
        let columns = if class == SizeClass::Compact { 1 } else { 2 };
        let model = self.feed.model();
        let total = model.cards.total;
        let mut list = div()
            .id("forum-list")
            .role(Role::List)
            .aria_label(SharedString::new_static(words::POSTS))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_wrap()
            .content_start()
            .justify_center()
            .px(s.s3)
            .py(s.s3)
            .on_scroll(cx.listener(|screen, _: &ScrollEvent, _, cx| {
                screen.scrolled(cx);
            }));
        for (i, post) in model.cards.rows.iter().enumerate() {
            let open = post.open;
            let on_open = cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(ForumEvent::Open(open));
            });
            let at = model.cards.start + i;
            list = list.child(card::item(
                at,
                total,
                columns,
                post,
                &self.cards.handle(i),
                on_open,
                cx,
            ));
        }
        let list = focus::roving(list, Axis::Both, cards, Self::moved, cx);
        let footer = self.footer(cx);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list)
                    .child(scrollbar("forum-bar", &self.scroll)),
            )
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
