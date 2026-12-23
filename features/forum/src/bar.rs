//! What stands round the cards: the bar over them (the tag filters, Manage tags, the sort and
//! New post, the sample's order), and the list's end (the next page coming, or failed with Try
//! again; or how to find the posts past those it loads).

use std::sync::Arc;

use gpui::Context;
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::forum::words;
use kizuna_ui_kit::button::{ButtonStyle, Popup, button, icon_button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::muted;

use crate::screen::{ForumEvent, ForumScreen};

impl ForumScreen {
    /// The bar over the grid: the forum's tags as filter chips (a group, when it has tags),
    /// then Manage tags (who manages it, once they are known), the sort and New post at
    /// its end.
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
        // Who manages the forum sets its tags (a dialog follows), once they are known.
        let manage = model.set_tags.then(|| {
            icon_button("forum-manage-tags", Icon::Tag, words::MANAGE_TAGS)
                .popup(Popup::Dialog)
                .focusable(&self.manage_tags)
                .on_click(cx.listener(|screen, _: &ClickEvent, window, cx| {
                    screen.edit_tags(window, cx);
                }))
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
            .children(manage)
            .child(sort)
            .child(new_post)
    }

    /// The list's end: the next page coming, or it failed with Try again (that page again);
    /// or the first page, asked again after reconnecting, failed (Try again asks again); or
    /// there are more posts than the grid loads, and how to find them.
    pub(crate) fn footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        if model.full {
            return Some(
                div()
                    .child(muted(words::FULL).readable("forum-full"))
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
}
