//! The composer's status text (docs/04 §9.3 "Composer", *Status text*): `caption`, `text-muted`,
//! tabular, after an icon at `size-icon-sm`. **Slow mode:** `hourglass` and the countdown
//! ("12 s"). **Offline:** `cloud-off` and "Will send when you're back online". The words are
//! the caller's, read on their own (a label); announcing a change is the caller's live region.

use std::sync::Arc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::part_id;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, TypographyExt as _};

/// What the status text says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    /// Slow mode counts down (`hourglass`).
    Slow,
    /// Not connected: what is sent waits (`cloud-off`).
    Offline,
}

/// The status text. Build it with [`composer_status`].
#[derive(IntoElement)]
pub struct ComposerStatus {
    kind: StatusKind,
    text: SharedString,
}

/// The status text for `kind`, saying `text` ("12 s").
#[must_use]
pub fn composer_status(kind: StatusKind, text: impl Into<SharedString>) -> ComposerStatus {
    ComposerStatus {
        kind,
        text: text.into(),
    }
}

impl RenderOnce for ComposerStatus {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let glyph = match self.kind {
            StatusKind::Slow => Icon::Hourglass,
            StatusKind::Offline => Icon::CloudOff,
        };
        let id = ElementId::Name("composer-status".into());
        let style = theme.text.caption.tabular();
        div()
            .flex()
            .items_center()
            .gap(theme.space.s1)
            .min_w_0()
            .child(icon(glyph).icon_size(IconSize::Sm).color(IconColor::Muted))
            .child(
                div()
                    .id(part_id(&id, "words"))
                    .min_w_0()
                    .truncate()
                    .role(Role::Label)
                    .aria_label(self.text.clone())
                    .type_style(&style)
                    .text_color(theme.colors.text_muted)
                    .child(self.text),
            )
    }
}
