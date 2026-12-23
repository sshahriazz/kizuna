//! A tag's row in Manage tags: its emoji (the picker), its name, and its menu.

use gpui::{Context, Entity, FocusHandle, Subscription};
use kizuna_client_view::forum::{ForumTagId, words};
use kizuna_ui_kit::button::{ButtonStyle, Popup, button, icon_button};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::form::{FieldLayout, FormField, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self as kit_menu, Menu, MenuEntry, item, separator};
use kizuna_ui_kit::overlay::{Kind, Side, TriggerBounds};
use kizuna_ui_kit::prelude::*;

use super::TagsForm;

/// One tag's row.
pub(super) struct Row {
    /// Its key in this dialog (its place changes).
    pub key: usize,
    /// The forum's tag it is; `None`: a new one.
    pub id: Option<ForumTagId>,
    pub emoji: SharedString,
    pub name: Entity<TextField>,
    pub emoji_stop: FocusHandle,
    pub emoji_at: TriggerBounds,
    pub menu_stop: FocusHandle,
    pub menu_at: TriggerBounds,
    pub _typed: Subscription,
}

/// What a tag's menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Act {
    Up,
    Down,
    NoEmoji,
    Remove,
}

impl TagsForm {
    fn open_menu(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(place) else {
            return;
        };
        let key = row.key;
        let me = cx.weak_entity();
        let entry = |id: &'static str, label: &'static str, act: Act| {
            let me = me.clone();
            item(id, label).on_choose(move |window, cx| {
                let me = me.clone();
                // Once the menu has closed and given focus back.
                window.defer(cx, move |window, cx| {
                    let _ = me.update(cx, |form, cx| form.act(key, act, window, cx));
                });
            })
        };
        let mut entries: Vec<MenuEntry> = vec![
            entry("tag-menu-up", words::MOVE_UP, Act::Up)
                .icon(Icon::ArrowUp)
                .disabled(place == 0)
                .entry(),
            entry("tag-menu-down", words::MOVE_DOWN, Act::Down)
                .icon(Icon::ArrowDown)
                .disabled(place + 1 == self.rows.len())
                .entry(),
        ];
        if !row.emoji.is_empty() {
            entries.push(entry("tag-menu-no-emoji", words::NO_EMOJI, Act::NoEmoji).entry());
        }
        entries.push(separator());
        entries.push(
            entry("tag-menu-remove", words::REMOVE_TAG, Act::Remove)
                .icon(Icon::Trash)
                .destructive()
                .entry(),
        );
        let name = words::tag_actions(&Self::text(row, cx), place);
        let at = kit_menu::below(row.menu_at.get());
        self.menu.open(
            Kind::Menu,
            |form: &mut Self| &mut form.menu,
            move |window, cx| Menu::new(name, entries, at, window, cx),
            window,
            cx,
        );
    }

    /// Opens the emoji picker by the tag's emoji; a pick sets it.
    fn pick(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(place) else {
            return;
        };
        let (key, at) = (row.key, row.emoji_at.get());
        let picker = self.picker.open(
            Kind::Popover,
            |form: &mut Self| &mut form.picker,
            move |window, cx| EmojiPicker::new(Opener::Tag, at, Side::Below, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe(
            &picker,
            move |form: &mut Self, _, event: &PickerEvent, cx| {
                let PickerEvent::Picked { emoji, .. } = event;
                if let Some(row) = form.rows.iter_mut().find(|r| r.key == key) {
                    row.emoji = emoji.clone();
                    cx.notify();
                }
            },
        );
        self.picker.keep(picked);
    }

    /// Tag `place`'s row.
    pub(super) fn row(&self, place: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        let name = Self::text(row, cx);
        let key = row.key;
        let emoji_name = words::tag_emoji(&name, place, &row.emoji);
        let pick = cx.listener(move |form: &mut Self, _: &ClickEvent, window, cx| {
            form.pick(place, window, cx);
        });
        let emoji = if row.emoji.is_empty() {
            icon_button(("tag-emoji", key), Icon::Smile, emoji_name)
                .popup(Popup::Dialog)
                .focusable(&row.emoji_stop)
                .on_click(pick)
                .into_any_element()
        } else {
            button(("tag-emoji", key), row.emoji.clone())
                .variant(ButtonStyle::Ghost)
                .accessible_name(emoji_name)
                .popup(Popup::Dialog)
                .focusable(&row.emoji_stop)
                .on_click(pick)
                .into_any_element()
        };
        let menu = icon_button(
            ("tag-menu", key),
            Icon::Dots,
            words::tag_actions(&name, place),
        )
        .popup(Popup::Menu)
        .focusable(&row.menu_stop)
        .on_click(cx.listener(move |form, _: &ClickEvent, window, cx| {
            form.open_menu(place, window, cx);
        }));
        div()
            .flex()
            .items_start()
            .gap(cx.theme().space.s1)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(emoji)
                    .child(row.emoji_at.track()),
            )
            .child(
                div().flex_1().min_w_0().child(
                    FormField::text(("tag-name", key), &row.name).layout(FieldLayout::Hidden),
                ),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(menu)
                    .child(row.menu_at.track()),
            )
    }
}
