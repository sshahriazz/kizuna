//! Choosing a post's tags: the forum's tags as toggles in a group named "Tags", with how many a
//! post takes under them (a new post's, and Edit post's).

use std::rc::Rc;

use gpui::FocusHandle;
use kizuna_client_view::forum::{ForumTagId, TagChip, words};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::form::{FormField, form_field};
use kizuna_ui_kit::prelude::*;

/// The toggles' Tab stops, one per tag shown so far.
#[derive(Default)]
pub struct TagStops(Vec<FocusHandle>);

impl TagStops {
    /// A stop for each of `count` tags.
    pub fn of(&mut self, count: usize, cx: &App) -> &[FocusHandle] {
        while self.0.len() < count {
            self.0.push(cx.focus_handle().tab_stop(true));
        }
        &self.0[..count]
    }
}

/// `tags` as toggles, `on_toggle` told the one pressed; `None` when the forum has none. Their
/// ids start with `id`.
pub fn tag_choices(
    id: &'static str,
    tags: &[TagChip],
    stops: &mut TagStops,
    on_toggle: impl Fn(ForumTagId, &mut App) + 'static,
    cx: &App,
) -> Option<FormField> {
    if tags.is_empty() {
        return None;
    }
    let on_toggle = Rc::new(on_toggle);
    let chips: Vec<AnyElement> = tags
        .iter()
        .zip(stops.of(tags.len(), cx))
        .enumerate()
        .map(|(i, (tag, stop))| {
            let (tag_id, on_toggle) = (tag.id, Rc::clone(&on_toggle));
            let chip = filter_chip(
                SharedString::from(format!("{id}-tag-{i}")),
                tag.name.clone(),
            )
            .toggle_state(tag.on)
            .disabled(tag.disabled)
            .focusable(stop)
            .on_toggle(move |_, _, cx| on_toggle(tag_id, cx));
            let chip = if tag.emoji.is_empty() {
                chip
            } else {
                chip.emoji(tag.emoji.clone())
            };
            chip.into_any_element()
        })
        .collect();
    let group = div()
        .id(SharedString::from(format!("{id}-tag-group")))
        .role(Role::Group)
        .aria_label(SharedString::new_static(words::TAGS))
        .flex()
        .flex_wrap()
        .gap(cx.theme().space.s1_5)
        .children(chips);
    Some(
        form_field(SharedString::from(format!("{id}-tags")), words::TAGS)
            .control(group)
            .hint(words::TAGS_HINT),
    )
}
