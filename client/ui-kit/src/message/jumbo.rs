//! A message of only emoji, drawn jumbo (docs/04 §8.8.2, §9.6): each at `size-emoji-jumbo`,
//! `space-1` apart, wrapping. Stills, or, given their playbacks, each in its own leaf view
//! ([`crate::emoji::AnimatedEmoji`]) so a play redraws that view and its thin parents only.

use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    div,
};

use crate::ActiveTheme as _;
use crate::emoji::{EmojiProps, EmojiSize, Playback, animated_emoji, catalog, emoji_still};

/// Jumbo emoji, if the kit knows every one: stills, or each in its leaf view on its playback.
pub(super) fn jumbo(
    emoji: &[SharedString],
    playing: Option<&[Playback]>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if emoji.is_empty() || emoji.iter().any(|e| catalog().find(e).is_none()) {
        return None;
    }
    let gap = cx.theme().space.s1;
    let stills: Vec<AnyElement> = emoji
        .iter()
        .enumerate()
        .map(|(i, e)| match playing.and_then(|p| p.get(i)) {
            Some(playback) => {
                let props = EmojiProps {
                    playback: Some(playback.clone()),
                    hoverable: true,
                    ..EmojiProps::still(EmojiSize::Jumbo)
                };
                let id = ElementId::NamedInteger(SharedString::new_static("jumbo"), i as u64);
                animated_emoji(id, e.clone(), props, window, cx).into_any_element()
            }
            None => emoji_still(e.clone(), EmojiSize::Jumbo, window, cx),
        })
        .collect();
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(gap)
            .children(stills)
            .into_any_element(),
    )
}
