//! The typing indicator (docs/04 §9.6 *Typing indicator*): a line `layout-typing-line` tall
//! between the list and the composer, in the reading column ([`crate::layout::ReadingColumn`]),
//! starting where the plate's content starts; three dots
//! (`size-typing-dot` across, `corner-dot` corners, `space-typing-dot` apart, `text-muted`,
//! looping as the `typing-dots` variant says), then `space-2` later the sentence in `small` at
//! its typing size and weight, `text-muted`, the names at its typing-name weight in
//! `text-secondary`. Exposed as text, never announced (it would interrupt).
//!
//! The dots loop with `with_animation`: put the line in a small view of its own, never in a
//! region (motion/loops.rs). With nobody typing the line keeps its height, empty, so the list
//! never moves. It fades in as someone starts and out as they stop (§7.3 row 37,
//! `duration-small`, at once under reduce motion; [`TypingLine::fades`]), the owner keeping its
//! [`Presence`] and the last words while they fade.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, Window, div,
};

use crate::layout::ReadingColumn as _;
use crate::motion::loops::typing_dots;
use crate::motion::{Presence, choreography};
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, TypographyExt as _};

/// The typing line. Build it with [`typing_line`].
#[derive(IntoElement)]
pub struct TypingLine {
    id: ElementId,
    pieces: Vec<(SharedString, bool)>,
    /// Its fade, and whether someone is typing now.
    fade: Option<(Presence, bool)>,
}

/// Who is typing, as pieces of the sentence, each `true` when it is a name (`[("Aiko", true),
/// (" is typing…", false)]`); none: nobody. With element `id`.
#[must_use]
pub fn typing_line(id: impl Into<ElementId>, pieces: Vec<(SharedString, bool)>) -> TypingLine {
    TypingLine {
        id: id.into(),
        pieces,
        fade: None,
    }
}

impl TypingLine {
    /// Fades in and out with `fade` (§7.3 row 37): in while `typing`, out once nobody is. Give
    /// it the last pieces while it fades out (the owner keeps them), and make `fade` with
    /// [`Presence::settled`] when the conversation opens, so a line already there doesn't
    /// enter again. Without it the line shows and goes at once.
    #[must_use]
    pub fn fades(mut self, fade: &Presence, typing: bool) -> Self {
        self.fade = Some((fade.clone(), typing));
        self
    }
}

/// A run in `style` and `colour`.
fn run(len: usize, style: &TypeStyle, color: gpui::Hsla) -> TextRun {
    TextRun {
        len,
        font: gpui::Font {
            family: style.family.clone(),
            features: style.features.clone(),
            fallbacks: style.fallbacks.clone(),
            weight: style.weight,
            style: gpui::FontStyle::Normal,
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

impl RenderOnce for TypingLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = std::sync::Arc::clone(cx.theme());
        let (c, s, t) = (&theme.colors, &theme.space, &theme.text);
        let line = div()
            .id(self.id.clone())
            .flex_none()
            .h(theme.layout.typing_line)
            .flex()
            .items_center()
            .gap(s.s2)
            .reading_column(&theme)
            .pl(s.message_x);
        let opacity = match &self.fade {
            Some((fade, typing)) => {
                let policy = choreography::typing_line(&theme.motion).presence;
                let sample = fade.sample(*typing, &policy, window, cx);
                if !sample.should_render() {
                    return line;
                }
                sample.opacity()
            }
            None => 1.0,
        };
        if self.pieces.is_empty() {
            return line;
        }
        let line = line.opacity(opacity);
        let text: String = self.pieces.iter().map(|(p, _)| p.as_ref()).collect();
        let runs = self
            .pieces
            .iter()
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, name)| {
                if *name {
                    run(p.len(), &t.small_typing_name, c.text_secondary)
                } else {
                    run(p.len(), &t.small_typing, c.text_muted)
                }
            })
            .collect();
        let size = theme.size.typing_dot;
        let gap = s.typing_dot;
        let radius = theme.corner.dot.radius(size);
        let ink = c.text_muted;
        let dots = typing_dots(
            div().flex().items_center().gap(gap),
            "dots",
            cx,
            move |row, opacity| {
                row.children(opacity.map(|o| div().size(size).rounded(radius).bg(ink).opacity(o)))
            },
        );
        line.child(dots).child(
            div()
                .id("words")
                .min_w_0()
                .role(Role::Label)
                .aria_label(SharedString::from(text.clone()))
                .type_style(&t.small_typing)
                .child(StyledText::new(text).with_runs(runs)),
        )
    }
}
