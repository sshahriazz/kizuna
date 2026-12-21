//! The read-only strip (docs/04 §9.3 "Composer", *Read-only*): when you may read a channel but
//! not post, it stands where the frame would (`space-composer-edge` from the pane's bottom, in
//! the reading column its owner sets) with its radius: `bg-sunken`, `border-subtle` at `line-edge`, no shadow; `eye` at
//! `size-icon-md` and the caller's words ("You can read #deploys but not post.") in `small`
//! `text-muted`. It is text read on its own, not a Tab stop.

use std::sync::Arc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::part_id;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The read-only strip. Build it with [`read_only_strip`].
#[derive(IntoElement)]
pub struct ReadOnlyStrip {
    id: ElementId,
    text: SharedString,
}

/// The strip saying `text`, with element `id`.
#[must_use]
pub fn read_only_strip(id: impl Into<ElementId>, text: impl Into<SharedString>) -> ReadOnlyStrip {
    ReadOnlyStrip {
        id: id.into(),
        text: text.into(),
    }
}

impl RenderOnce for ReadOnlyStrip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let strip = div()
            .flex()
            .items_center()
            .gap(s.s2)
            .min_w_0()
            .px(s.composer_field.x)
            .py(s.s3)
            .bg(c.bg_sunken)
            .border(theme.line.edge)
            .border_color(c.border_subtle)
            .rounded(theme.radius.composer)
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
