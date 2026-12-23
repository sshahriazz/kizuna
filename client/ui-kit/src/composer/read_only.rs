//! The read-only strip (docs/04 §9.3 "Composer", *Read-only*): when you may read a channel but
//! not post, it stands where the frame would (`space-composer-edge` from the pane's bottom, in
//! the reading column its owner sets) with its radius: `bg-sunken`, `border-subtle` at `line-edge`, no shadow; `eye` at
//! `size-icon-md` and the caller's words ("You can read #deploys but not post.") in `small`
//! `text-muted`. It is text read on its own, not a Tab stop; F6 lands on the region around it
//! ([`ReadOnlyStrip::region`]), and the strip shows the focus ring then.

use std::sync::Arc;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::part_id;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::press::{Look, ring_shown, still};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The read-only strip. Build it with [`read_only_strip`].
#[derive(IntoElement)]
pub struct ReadOnlyStrip {
    id: ElementId,
    text: SharedString,
    region: Option<FocusHandle>,
}

/// The strip saying `text`, with element `id`.
#[must_use]
pub fn read_only_strip(id: impl Into<ElementId>, text: impl Into<SharedString>) -> ReadOnlyStrip {
    ReadOnlyStrip {
        id: id.into(),
        text: text.into(),
        region: None,
    }
}

impl ReadOnlyStrip {
    /// The region around it, which takes focus in the field's place (F6): the strip draws its
    /// ring while it has focus from the keyboard.
    #[must_use]
    pub fn region(mut self, region: &FocusHandle) -> Self {
        self.region = Some(region.clone());
        self
    }
}

impl RenderOnce for ReadOnlyStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let rest = Look {
            fill: Some(c.bg_sunken),
            edge: Some(c.border_subtle),
            ..Look::default()
        };
        let look = if ring_shown(self.region.as_ref(), window, cx) {
            rest.focused(&theme)
        } else {
            rest
        };
        let strip = div()
            .id(part_id(&self.id, "strip"))
            .flex()
            .items_center()
            .gap(s.s2)
            .min_w_0()
            .px(s.composer_field.x)
            .py(s.s3)
            .border(theme.line.edge)
            .rounded(theme.radius.composer);
        let strip = still(strip, &look, &theme)
            .child(
                icon(Icon::Eye)
                    .icon_size(IconSize::Md)
                    .color(IconColor::Muted),
            )
            .child(
                div()
                    .id(part_id(&self.id, "words"))
                    .flex_1()
                    .min_w_0()
                    .role(Role::Label)
                    .aria_label(self.text.clone())
                    .type_style(&theme.text.small)
                    .text_color(c.text_muted)
                    .child(self.text),
            );
        div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .pb(s.composer_edge)
            .child(strip)
    }
}
