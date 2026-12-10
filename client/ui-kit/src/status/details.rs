//! A screen error's expandable "Details" row (docs/04 §9.8 *Error states*, §12): a quiet
//! button, "Details" in `small` `text-secondary` with a `chevron` at `size-icon-sm` turned
//! while it is shut, that opens a well holding the error's ID in `code`. Screen readers hear a
//! button, collapsed or expanded. It keeps whether it is open, and its Tab stop, beside it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};

use super::child_id;
use crate::button::style::quiet;
use crate::card::well;
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Press, follow};
use crate::text::mono;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

/// Whether the row is open, and its Tab stop.
struct Kept {
    open: bool,
    focus: FocusHandle,
}

/// The row with element `id`, holding `error_id`.
pub(super) fn details(
    id: ElementId,
    error_id: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let kept = window.use_keyed_state(child_id(&id, "kept"), cx, |_, cx| Kept {
        open: false,
        focus: cx.focus_handle().tab_stop(true),
    });
    let (open, focus) = {
        let kept = kept.read(cx);
        (kept.open, kept.focus.clone())
    };
    let theme = Arc::clone(cx.theme());
    let (s, c) = (&theme.space, &theme.colors);
    let layers = quiet(c.text_secondary, false, &theme);
    let press = Press::default()
        .focusable(&focus)
        .on_click(move |_, _, cx| {
            kept.update(cx, |kept, cx| {
                kept.open = !kept.open;
                cx.notify();
            });
        });
    let looks = layers.resolve(press.status(window, cx), &theme);
    // Shut, the chevron is turned as a collapsed section's is (§8.6).
    let pose = if open {
        Pose::REST
    } else {
        Pose {
            degrees: theme.motion.icon.turn,
            ..Pose::REST
        }
    };
    let rest = c.text_secondary;
    let chevron = glyph(
        Icon::Chevron,
        false,
        IconSize::Sm.of(&theme),
        rest,
        pose,
        &theme,
    );
    let row_id = child_id(&id, "toggle");
    let selector = row_id.to_string();
    let row = div()
        .id(row_id)
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label("Details")
        .aria_expanded(open)
        .flex()
        .items_center()
        .gap(s.s1)
        .h(theme.size.control_sm)
        .px(s.s3)
        .rounded(theme.radius.button)
        .type_style(&theme.text.small)
        .child("Details")
        .child(follow(chevron, &looks, rest));
    let row = press.wire(row, &layers, window, cx);
    let held = open.then(|| {
        well()
            .named(child_id(&id, "well"), "Details")
            .child(mono(error_id).readable(child_id(&id, "code")))
    });
    div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .gap(s.s2)
        .child(row)
        .children(held)
        .into_any_element()
}
