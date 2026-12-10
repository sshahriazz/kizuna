//! The parts of a reaction chip that move (docs/04 §7.3 rows 52–56 and 61, K20): the emoji in
//! its fixed box, with the pop and the burst, and the count's cross-fade. The chip
//! ([`super::reaction`]) lays them out; [`ReactionMotion`] says where they stand each frame.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    div,
};

use super::reaction::reaction_count;
use crate::emoji::{
    EmojiProps, EmojiSize, ReactionFrame, ReactionMotion, animated_emoji, burst_view, emoji_still,
};
use crate::list_item::CountFrame;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The emoji in its fixed `size-emoji-reaction` box, so the pop moves nothing around it.
/// Without motion, its still (the history's chips, held pictures). With it, its leaf view
/// (which plays and pops) and, while it runs, the burst centred on it.
pub(super) fn emoji(
    id: &ElementId,
    text: &SharedString,
    motion: Option<(&ReactionMotion, ReactionFrame)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some((motion, frame)) = motion else {
        return emoji_still(text.clone(), EmojiSize::Reaction, window, cx);
    };
    let side = cx.theme().size.emoji_reaction;
    let props = EmojiProps {
        size: EmojiSize::Reaction,
        playback: Some(motion.playback().clone()),
        scale: frame.pop,
        label: None,
        hoverable: false,
    };
    let art = animated_emoji(format!("{id}-emoji"), text.clone(), props, window, cx);
    let burst = frame
        .burst
        .then(|| burst_view(format!("{id}-burst"), motion.burst(), window, cx));
    div()
        .relative()
        .flex_none()
        .size(side)
        .child(art)
        .when_some(burst, |el, burst| {
            // A point at the emoji's centre; the dots are laid around it.
            el.child(div().absolute().top(side / 2.).left(side / 2.).child(burst))
        })
        .into_any_element()
}

/// The count in `caption` (reaction weight): the number now, and the number before fading
/// out in its place while it does (rows 53, 55, 56).
pub(super) fn count(frame: CountFrame, theme: &Theme) -> AnyElement {
    let number = |count: u32, opacity: f32| {
        div()
            .when(opacity < 1.0, |d| d.opacity(opacity))
            .child(reaction_count(count))
    };
    div()
        .relative()
        .type_style(&theme.text.caption_reaction)
        .child(number(frame.count, frame.opacity))
        .when_some(frame.leaving, |d, (before, opacity)| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(number(before, opacity)),
            )
        })
        .into_any_element()
}
