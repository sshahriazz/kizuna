//! The status word (docs/04 §9.7 "Tag and status"): a dot in a tone's solid, then its word.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::theme::Tone;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A status: a dot and a word. Build it with [`status`].
#[derive(IntoElement)]
pub struct StatusLabel {
    id: ElementId,
    tone: Tone,
    word: SharedString,
    decorative: bool,
}

/// `word` ("Active", "Paused", "Revoked") after a `size-dot` dot in `tone`'s `-solid` (a
/// neutral status's is `text-muted`), with element `id`, heard as a label with its word: the
/// colour is never the only signal.
#[must_use]
pub fn status(id: impl Into<ElementId>, tone: Tone, word: impl Into<SharedString>) -> StatusLabel {
    StatusLabel {
        id: id.into(),
        tone,
        word: word.into(),
        decorative: false,
    }
}

impl StatusLabel {
    /// Only decorates: the row around it says the word already, so screen readers skip it.
    #[must_use]
    pub const fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }
}

impl RenderOnce for StatusLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let dot = div()
            .flex_none()
            .size(theme.size.dot)
            .rounded_full()
            .bg(theme.tone(self.tone).solid);
        let el = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1_5)
            .type_style(&theme.text.small)
            .text_color(theme.colors.text_secondary)
            .whitespace_nowrap()
            .child(dot)
            .child(self.word.clone());
        if self.decorative {
            el
        } else {
            el.role(Role::Label).aria_label(self.word)
        }
    }
}
