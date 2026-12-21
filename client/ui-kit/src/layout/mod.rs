//! Page scaffolding (docs/04 §9.10 "Pages", §5): how a page's parts sit, so pages differ in
//! content, never in margins; and the [`divider`] that rules them off.
//!
//! - A **settings page** ([`PageKind::Settings`]): a column at most `layout-content-max` wide,
//!   centred, `space-8` from the top and the bottom and `space-6` from the sides; its page
//!   sections `space-8` apart (each a [`Section`](crate::heading::Section), whose form sections
//!   are `space-6` apart).
//! - An **onboarding screen** ([`PageKind::Onboarding`]: server picker, sign in, username, join
//!   by invite, first run, update required): a centred column `size-dialog-md` wide on
//!   `bg-app`, `space-16` from the top (`space-12` in a short window, under
//!   `layout-breakpoint-short`), its parts `space-6` apart: a
//!   [`headline`](crate::heading::headline), one or two sentences, then the primary action,
//!   full width. In a compact window it keeps the compact dialog margin at its sides.
//!
//! Both scroll in a [`ScrollArea`](crate::scroll::ScrollArea) that fills the pane. A settings
//! page built round one long list ([`PageBody::fill`]: workspace members) doesn't: its column
//! fills the pane's height, its title and search stay, and the list (the child the page makes
//! `flex_1`) scrolls inside it, so an action bar can stay pinned at the pane's foot.
//!
//! A message pane's parts sit in the [`ReadingColumn`] (`column`): the rows, a thread's root,
//! the typing line and the composer share its insets, so their edges line up.

mod column;
mod divider;
mod preview;
mod side_nav;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    ScrollHandle, Styled as _, Window, div,
};

pub use column::{ReadingColumn, reading_insets};
pub use divider::{Divider, divider};
pub use side_nav::{SideNav, side_nav};

use crate::ActiveTheme as _;
use crate::responsive::{SizeClass, WindowClass};
use crate::scroll::scroll_area;

/// What a page is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PageKind {
    /// A settings page: a reading column of sections.
    #[default]
    Settings,
    /// An onboarding screen: a narrow column under a headline.
    Onboarding,
}

/// A page's body. Build it with [`page_body`]; its children are its sections (or an onboarding
/// screen's parts).
#[derive(IntoElement)]
pub struct PageBody {
    id: ElementId,
    kind: PageKind,
    handle: Option<ScrollHandle>,
    fill: bool,
    children: Vec<AnyElement>,
}

/// A page's body with element `id`, filling its pane and scrolling.
#[must_use]
pub fn page_body(id: impl Into<ElementId>) -> PageBody {
    PageBody {
        id: id.into(),
        kind: PageKind::Settings,
        handle: None,
        fill: false,
        children: Vec::new(),
    }
}

impl PageBody {
    /// A settings page (the default) or an onboarding screen.
    #[must_use]
    pub const fn kind(mut self, kind: PageKind) -> Self {
        self.kind = kind;
        self
    }

    /// A settings page that doesn't scroll as a whole: its column fills the pane's height (no
    /// space at its foot) and the page makes one child `flex_1` (`min_h_0`), a list that
    /// scrolls by itself, so what is above it stays in place.
    #[must_use]
    pub const fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Scrolls through `handle`, so its owner can move the page (to a section asked for).
    #[must_use]
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl ParentElement for PageBody {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let class = WindowClass::of(window, cx);
        let compact = class.width == SizeClass::Compact;
        let theme = cx.theme();
        let (s, l) = (&theme.space, &theme.layout);
        let column = div()
            .w_full()
            .mx_auto()
            .flex()
            .flex_col()
            .min_w_0()
            .children(self.children);
        let column = match self.kind {
            PageKind::Settings => column
                .max_w(l.content_max)
                .pt(s.s8)
                .pb(s.s8)
                .px(s.s6)
                .gap(s.s8),
            PageKind::Onboarding => column
                .max_w(theme.size.dialog_md)
                .pt(if class.short { s.s12 } else { s.s16 })
                .pb(s.s12)
                .when(compact, |el| el.px(l.compact_dialog_margin))
                .gap(s.s6),
        };
        let onboarding = self.kind == PageKind::Onboarding;
        let bg = theme.colors.bg_app;
        if self.fill && !onboarding {
            return div()
                .id(self.id)
                .size_full()
                .min_h_0()
                .flex()
                .flex_col()
                .child(column.pb(s.s0).h_full().min_h_0().gap(s.s6))
                .into_any_element();
        }
        let mut area = scroll_area(self.id).child(column);
        if let Some(handle) = &self.handle {
            area = area.track(handle);
        }
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .when(onboarding, |el| el.bg(bg))
            .child(area)
            .into_any_element()
    }
}
