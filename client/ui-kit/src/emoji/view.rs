//! `AnimatedEmoji` (docs/04 §8.8.7 item 4, §7.3 rows 52 and 61): an emoji that can play, in its
//! own leaf view, so the clock's tick redraws this small view (and the views above it, which
//! reuse their cached rows) and nothing else. A fixed box at a size token; its rest frame, or
//! the clock's cell of its sprite sheet while it plays; the pop's drawn size without moving
//! anything around it. Its playback is the caller's ([`Playback`]), keyed by message and emoji.
//!
//! Where an emoji can't play (the grid, menus) use [`super::emoji_still`] instead: no view.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, Role,
    SharedString, Styled as _, Window, canvas, div,
};
use gpui::{InteractiveElement as _, StatefulInteractiveElement as _};

use super::assets::{self, Key};
use super::catalog::{Ref, catalog};
use super::draw::{EmojiSize, as_text, emoji_box, emoji_still, paint_playing, paint_still};
use super::play::{Cause, Playback};
use super::sheet::device_side;
use super::source::Look;
use crate::ActiveTheme as _;
use crate::TypographyExt as _;
use crate::registry::{Component, Scope, Status};
use crate::traits::Clickable as _;

/// An emoji that can play, in its own leaf view. Make it with [`animated_emoji`].
pub struct AnimatedEmoji {
    text: SharedString,
    found: Option<Ref>,
    size: EmojiSize,
    playback: Option<Playback>,
    /// The pop's drawn size this frame (1 at rest).
    scale: f32,
    /// Its accessible name when it stands alone (a jumbo emoji); a chip names itself.
    label: Option<SharedString>,
    /// Plays while the pointer rests on its box (a jumbo emoji; a chip passes its own hover).
    hoverable: bool,
}

impl AnimatedEmoji {
    fn new(text: SharedString, size: EmojiSize) -> Self {
        Self {
            found: catalog().find(&text),
            text,
            size,
            playback: None,
            scale: 1.0,
            label: None,
            hoverable: false,
        }
    }
}

/// What the caller gives an [`AnimatedEmoji`] each frame.
#[derive(Debug, Clone)]
pub struct EmojiProps {
    pub size: EmojiSize,
    /// Its playback (keyed by message and emoji), or `None` for a still.
    pub playback: Option<Playback>,
    /// The pop's drawn size (1 at rest).
    pub scale: f32,
    /// Its accessible name when it stands alone; `None` inside a control that names it.
    pub label: Option<SharedString>,
    /// Plays while the pointer rests on its own box.
    pub hoverable: bool,
}

impl EmojiProps {
    /// A still at `size`, unnamed.
    #[must_use]
    pub const fn still(size: EmojiSize) -> Self {
        Self {
            size,
            playback: None,
            scale: 1.0,
            label: None,
            hoverable: false,
        }
    }
}

/// The leaf view of the emoji written `text`, kept by `id` in the view rendering now, with this
/// frame's `props`. Put the returned entity in the tree as a child.
pub fn animated_emoji(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    props: EmojiProps,
    window: &mut Window,
    cx: &mut App,
) -> Entity<AnimatedEmoji> {
    let text = text.into();
    let made = text.clone();
    let view = window.use_keyed_state(id, cx, move |_, _| AnimatedEmoji::new(made, props.size));
    view.update(cx, |v, _| {
        if v.text != text {
            *v = AnimatedEmoji::new(text, props.size);
        }
        v.size = props.size;
        v.playback = props.playback;
        v.scale = props.scale;
        v.label = props.label;
        v.hoverable = props.hoverable;
    });
    view
}

impl Render for AnimatedEmoji {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let side = self.size.side(&theme);
        let device = device_side(side, window.scale_factor());
        let Some(emoji) = self.found else {
            return named(as_text(self.text.clone(), side, &theme), self.label.clone());
        };
        let animates = assets::can_animate(emoji, cx);
        let look = if animates { Look::Rest } else { Look::Glyph };
        let key = Key {
            emoji,
            look,
            side: device,
        };
        if assets::missing(key, cx) {
            return named(as_text(self.text.clone(), side, &theme), self.label.clone());
        }
        let playback = self.playback.clone().filter(|_| animates);
        let scale = self.scale;
        let painter = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| match &playback {
                Some(p) => paint_playing(emoji, p, scale, bounds, window, cx),
                None => {
                    let side = device_side(bounds.size.width, window.scale_factor());
                    paint_still(emoji, look, side, bounds, window, cx);
                }
            },
        )
        .size(side);
        let hover = self.playback.clone().filter(|_| self.hoverable && animates);
        let el = emoji_box(side).child(painter);
        let me = cx.entity_id();
        let el = match hover {
            Some(p) => div()
                .id("emoji-hover")
                .child(el)
                .on_hover(move |on, _, cx| {
                    let now = cx.background_executor().now();
                    let _ = p.hover(*on, now);
                    cx.notify(me);
                })
                .into_any_element(),
            None => el.into_any_element(),
        };
        named(el, self.label.clone())
    }
}

/// `el` named `label` as an image, when it stands alone.
fn named(el: AnyElement, label: Option<SharedString>) -> AnyElement {
    match label {
        Some(label) => div()
            .id("emoji")
            .role(Role::Image)
            .aria_label(label)
            .child(el)
            .into_any_element(),
        None => el,
    }
}

/// docs/04 §3.4's test line: its emoji are the OS's (text) until GPUI draws a bundled COLRv1
/// font (§8.8.1, F-D6); the page shows Noto's beside them so the gaps stay visible.
const SCRIPTS: &str = "Kizuna Ωμέγα Привет Tiếng Việt 日本語 中文 한국어 עברית العربية ⌘⌥⇧ 👍 🇯🇵";

/// The preview's playbacks, kept across frames.
struct Shown {
    mine: Playback,
    hovered: [Playback; 5],
}

impl Component for AnimatedEmoji {
    const NAME: &'static str = "Animated emoji";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An emoji in its fixed box that can play Noto's animation \
        once at a moment or in a loop while the pointer rests on it, stepped by the one emoji \
        clock; its rest frame otherwise, and under reduce motion. Below, every size's still \
        rasterised at 1x and at 2x; a sample of stills, each beside Noto's own picture; and the \
        script test line, whose emoji are the system's, beside Noto's.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let shown = window.use_keyed_state("animated-emoji-preview", cx, |_, _| Shown {
            mine: Playback::new(),
            hovered: std::array::from_fn(|_| Playback::new()),
        });
        let (mine, hovered) = {
            let s = shown.read(cx);
            (s.mine.clone(), s.hovered.clone())
        };
        let sizes = [
            ("reaction", EmojiSize::Reaction),
            ("menu", EmojiSize::Menu),
            ("picker", EmojiSize::Picker),
            ("preview", EmojiSize::Preview),
            ("jumbo", EmojiSize::Jumbo),
        ];
        let mut row = div().flex().items_end().gap(theme.space.s4);
        for (i, (name, size)) in sizes.into_iter().enumerate() {
            let props = EmojiProps {
                playback: hovered.get(i).cloned(),
                label: Some(format!("grinning face, {name} size").into()),
                hoverable: true,
                ..EmojiProps::still(size)
            };
            let view = animated_emoji(("preview-size", i), "\u{1f600}", props, window, cx);
            row = row.child(view);
        }
        let play = {
            let mine = mine.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                mine.play(Cause::Mine, cx.background_executor().now());
                cx.refresh_windows();
            }
        };
        let party = EmojiProps {
            playback: Some(mine),
            label: Some("party popper".into()),
            ..EmojiProps::still(EmojiSize::Jumbo)
        };
        let party = animated_emoji("preview-party", "\u{1f389}", party, window, cx);
        let unknown = EmojiProps {
            label: Some("an emoji the build doesn't know".into()),
            ..EmojiProps::still(EmojiSize::Reaction)
        };
        // Emoji 17's distorted face: newer than the build's Emoji 16.0, so drawn as text.
        let unknown = animated_emoji("preview-unknown", "\u{1faea}", unknown, window, cx);
        let scripts = div()
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .child(
                div()
                    .type_style(&theme.text.body)
                    .text_color(theme.colors.text_primary)
                    .child(SCRIPTS),
            )
            .child(emoji_still("\u{1f44d}", EmojiSize::Reaction, window, cx))
            .child(emoji_still(
                "\u{1f1ef}\u{1f1f5}",
                EmojiSize::Reaction,
                window,
                cx,
            ));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .child(row)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.space.s4)
                    .child(party)
                    .child(crate::button::button("preview-play", "Play once").on_click(play))
                    .child(unknown),
            )
            .child(super::specimens::densities(window, cx))
            .child(super::specimens::beside_noto(window, cx))
            .child(scripts)
            .into_any_element()
    }
}
