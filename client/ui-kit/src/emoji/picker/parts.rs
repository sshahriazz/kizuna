//! The picker's parts, each drawn as its own cached view (docs/04 §8.8.6, R1's rule that a
//! playing emoji redraws only its own view): the header (the search field and the tabs), the
//! grid and the preview footer. A preview tick redraws the footer alone; the pointer moving
//! over the grid redraws the footer, and the grid only to take its keyboard ring away; the
//! picker changing (a key, a search, a tone, a popover) redraws them all, as each part
//! observes it.
//!
//! A cached view is laid out at the size it was given, so the header and the footer, whose
//! height is their content's, are measured as they draw (uncached until then); the grid fills
//! what is left.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels,
    Render, StyleRefinement, Styled as _, Subscription, WeakEntity, Window, canvas, div, px,
};

use super::EmojiPicker;
use crate::a11y;

/// Which part a [`Part`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    Header,
    Grid,
    Footer,
}

/// One part of the picker, drawn by the picker into its own view.
pub(super) struct Part {
    picker: WeakEntity<EmojiPicker>,
    which: Which,
    /// Its content's height as last drawn (the header, the footer).
    height: Rc<Cell<Pixels>>,
    /// Renders so far (tests: what a tick redrew).
    pub(super) renders: usize,
    _observe: Subscription,
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let which = self.which;
        let drawn = self.picker.update(cx, |p, cx| match which {
            Which::Header => p.header(cx),
            Which::Grid => p.grid(window, cx),
            Which::Footer => p.footer(window, cx),
        });
        let Ok(body) = drawn else {
            return div().into_any_element();
        };
        if which == Which::Grid {
            return body;
        }
        let height = Rc::clone(&self.height);
        let measure = canvas(
            move |b, window, _| {
                let was = height.replace(b.size.height);
                // Its content grew or shrank: the picker lays it out again next frame.
                if was != b.size.height && was > px(0.) {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .w_full()
            .child(body)
            .child(measure)
            .into_any_element()
    }
}

/// The picker's three parts.
pub(super) struct Parts {
    pub(super) header: Entity<Part>,
    pub(super) grid: Entity<Part>,
    pub(super) footer: Entity<Part>,
}

impl Parts {
    /// The parts of `picker`, each redrawn whenever the picker is.
    pub(super) fn new(picker: &Entity<EmojiPicker>, cx: &mut Context<EmojiPicker>) -> Self {
        let mut part = |which| {
            let picker = picker.clone();
            cx.new(|cx| Part {
                picker: picker.downgrade(),
                which,
                height: Rc::new(Cell::new(px(0.))),
                renders: 0,
                _observe: cx.observe(&picker, |_, _, cx| cx.notify()),
            })
        };
        Self {
            header: part(Which::Header),
            grid: part(Which::Grid),
            footer: part(Which::Footer),
        }
    }

    /// The parts as the panel's children: cached at their size (the grid filling the rest);
    /// the header and the footer drawn uncached until they have been measured.
    pub(super) fn elements(&self, window: &Window, cx: &Context<EmojiPicker>) -> [AnyElement; 3] {
        let fixed = |part: &Entity<Part>| {
            let height = part.read(cx).height.get();
            let view = AnyView::from(part.clone());
            if height > px(0.) {
                let style = StyleRefinement::default().flex_none().w_full().h(height);
                a11y::cached(view, style, window)
            } else {
                div().flex_none().w_full().child(view).into_any_element()
            }
        };
        let grid = a11y::cached(
            self.grid.clone(),
            StyleRefinement::default().flex_1().min_h_0().w_full(),
            window,
        );
        [fixed(&self.header), grid, fixed(&self.footer)]
    }

    /// Redraws only `which` (the picker itself is unchanged).
    pub(super) fn redraw(&self, which: Which, cx: &mut Context<EmojiPicker>) {
        let part = match which {
            Which::Header => &self.header,
            Which::Grid => &self.grid,
            Which::Footer => &self.footer,
        };
        part.update(cx, |_, cx| cx.notify());
    }
}
