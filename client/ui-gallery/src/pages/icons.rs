//! The Icons page (docs/04 §8, K10): every bundled icon in the shown identity's weight, then a
//! still icon's sizes, colours and states and the icon moments, from the kit's two registry
//! previews. The weight is read from the theme, so the identity switch above redraws it.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::icon::{Icon, IconElement, IconMoment, IconSize, icon};
use kizuna_ui_kit::registry::Component;

use crate::chrome::{labelled, page_header, section, wrap};

/// The whole page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let style = theme.icons;
    let about = format!(
        "Phosphor 2.1.1 (MIT), one library for every identity. This identity draws {}, its \
         marks in {} and the active set in {} when on. Icons are decoration: the control \
         they sit in carries the name (docs/04 §8).",
        style.weight.id(),
        style.mark_weight.id(),
        style.active_weight.id()
    );
    let glyphs = Icon::ALL.iter().map(|glyph| {
        let sample = div()
            .flex()
            .items_end()
            .gap(theme.space.s3)
            .child(icon(*glyph).icon_size(IconSize::Lg))
            .child(icon(*glyph));
        labelled(sample, glyph.name(), glyph.phosphor(), &theme)
    });
    let still = IconElement::preview(window, cx);
    let moments = IconMoment::preview(window, cx);
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s8)
        .child(page_header("Icons", about, &theme))
        .child(
            section("Every icon (size-icon-lg and size-icon-md)", &theme)
                .child(wrap(&theme).children(glyphs)),
        )
        .child(section("Sizes, colours and states", &theme).child(still))
        .child(section("Moments (docs/04 §8.6)", &theme).child(moments))
        .into_any_element()
}
