//! The scroll area (docs/04 §9.5 "Scrollbar"): content that scrolls vertically with the bar
//! over its right edge, built on [`scrollbar`]. It fills its container, or grows with its
//! content up to a height its caller gives. Keyboard and screen-reader users scroll it by
//! moving focus inside it, as everywhere else.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};

use super::{ContainScroll as _, scrollbar};

/// Content that scrolls. Build it with [`scroll_area`]; its children are the content.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: Option<ScrollHandle>,
    max_height: Option<Pixels>,
    contain: bool,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
}

/// A scroll area with element `id`, filling its container.
#[must_use]
pub fn scroll_area(id: impl Into<ElementId>) -> ScrollArea {
    ScrollArea {
        id: id.into(),
        handle: None,
        max_height: None,
        contain: false,
        label: None,
        children: Vec::new(),
    }
}

impl ScrollArea {
    /// Scrolls through `handle`, so its owner can read and move the scroll (jump to a section,
    /// keep a place). Without one, the area keeps its own.
    #[must_use]
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// Grows with its content up to `height` (a theme value), then scrolls: a log in a well, a
    /// list in a dialog. Without it, it fills its container.
    #[must_use]
    pub const fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Keeps the wheel to itself when it sits inside another scroller (a list in a dialog).
    #[must_use]
    pub const fn contain(mut self) -> Self {
        self.contain = true;
        self
    }

    /// Names it for screen readers ("Release notes"), when what it holds needs telling apart
    /// from what is beside it.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = match self.handle {
            Some(handle) => handle,
            None => window
                .use_keyed_state(self.id.clone(), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone(),
        };
        let scroller = div()
            .id("scroll")
            .w_full()
            .min_w_0()
            .overflow_y_scroll()
            // Only an up-and-down wheel scrolls it: a sideways swipe over a matrix, a table or
            // a code block scrolls that, never the page (GPUI would turn it into this one's).
            .restrict_scroll_to_axis()
            .track_scroll(&handle)
            .when(self.contain, |el| el.contain_scroll(&handle))
            .children(self.children);
        let (scroller, outer) = match self.max_height {
            Some(height) => (scroller.max_h(height), div().w_full()),
            None => (scroller.h_full(), div().size_full()),
        };
        outer
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .when_some(self.label, |el, label| {
                el.role(Role::ScrollView).aria_label(label)
            })
            .child(scroller)
            .child(scrollbar("bar", &handle))
    }
}
