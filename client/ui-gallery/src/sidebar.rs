//! The sidebar: the Gallery's pages, the fixed ones first, then a page per registered
//! component.

use gpui::{
    Context, Div, FocusHandle, InteractiveElement as _, ParentElement as _, Role, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::prelude::{Clickable as _, Selectable as _};
use kizuna_ui_kit::press::Specimen;

use crate::chrome::caption;
use crate::{Gallery, Page};

/// The pages, each a Tab stop through `focus` (in [`Page::all`]'s order), the one shown
/// selected.
pub fn sidebar(shown: Page, focus: &[FocusHandle], cx: &mut Context<Gallery>) -> Stateful<Div> {
    let pages = Page::all();
    let mut items = Vec::with_capacity(pages.len());
    for (page, handle) in pages.iter().copied().zip(focus) {
        let item = Specimen::new(page.id(), page.name())
            .selected(page == shown)
            .focusable(handle)
            .on_click(cx.listener(move |gallery, _, _, cx| gallery.show(page, cx)));
        items.push((page, item));
    }
    let theme = cx.theme();
    let (fixed, components): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|(page, _)| page.entry().is_none());
    let list = |title: &'static str, items: Vec<(Page, Specimen)>| {
        div()
            .flex()
            .flex_col()
            .gap(theme.space.row_gap)
            .child(caption(title, theme))
            .children(items.into_iter().map(|(_, item)| item))
    };
    div()
        .id("sidebar")
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .flex_none()
        .w(theme.layout.sidebar)
        .h_full()
        .p(theme.space.sidebar_inset)
        .bg(theme.colors.bg_sidebar)
        .border_r(theme.line.divider)
        .border_color(theme.colors.border_subtle)
        .child(
            div()
                .id("pages")
                .role(Role::Navigation)
                .aria_label("Pages")
                .flex()
                .flex_col()
                .gap(theme.space.section)
                .child(list("Gallery", fixed))
                .child(list("Components", components)),
        )
}
