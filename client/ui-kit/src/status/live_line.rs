//! The live line (docs/04 §9.8 *Live line*): one line saying what just happened ("Changes
//! saved."), in `small` in a status's `-text`, its icon (`circle-check`, `alert-circle`) at
//! `size-icon-sm`, `space-1-5` before it; a line whose part draws no icon (the launch screen's
//! "Taking longer than usual.", §9.5) leaves it out ([`LiveLine::without_icon`]). A `Status`
//! region read out politely when it appears, in every tone, a failure too (§9.8; lead,
//! 2026-12-10). It never wraps: a long line is cut short.

use std::sync::Arc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{tone_colour, tone_icon};
use crate::icon::{Icon, IconSize, icon};
use crate::press::{Politeness, live};
use crate::theme::Tone;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A live line. Build it with [`live_line`].
#[derive(IntoElement)]
pub struct LiveLine {
    id: ElementId,
    tone: Tone,
    text: SharedString,
    icon: Option<Icon>,
    bare: bool,
}

/// A live line in `tone` saying `text`, with element `id`.
#[must_use]
pub fn live_line(id: impl Into<ElementId>, tone: Tone, text: impl Into<SharedString>) -> LiveLine {
    LiveLine {
        id: id.into(),
        tone,
        text: text.into(),
        icon: None,
        bare: false,
    }
}

impl LiveLine {
    /// Its icon, where the status's own isn't the one.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// No icon: the words alone, where the part that shows the line draws none.
    #[must_use]
    pub const fn without_icon(mut self) -> Self {
        self.bare = true;
        self
    }
}

impl RenderOnce for LiveLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let colour = tone_colour(self.tone);
        let el = div()
            .id(self.id)
            .role(Role::Status)
            .aria_label(self.text.clone())
            .flex()
            .items_center()
            .gap(theme.space.s1_5)
            .min_w_0()
            .type_style(&theme.text.small)
            .text_color(colour.of(&theme))
            .children((!self.bare).then(|| {
                icon(self.icon.unwrap_or(tone_icon(self.tone)))
                    .icon_size(IconSize::Sm)
                    .color(colour)
            }))
            .child(div().min_w_0().truncate().child(self.text));
        live(el, Politeness::Polite)
    }
}
