//! The quick switcher's panel (docs/04 §9.9 *Quick switcher*, §7.3 row 8): a modal panel a
//! fifth of the window's height from its top, centred across it, over the scrim. The overlay
//! surface at level 4, `radius-xl`, `size-dialog-lg` wide (full width less
//! `compact-dialog-margin` each side in a compact window), up to 85 % of the window tall.
//!
//! - **Field:** the owner's field, drawn with no box of its own (the surface is the field: a
//!   frameless editor with its `search` icon), padded `space-3` × `space-4` with its own
//!   inset; a `line-divider` rule in `border-subtle` under it.
//! - **Results:** the owner's rows (line rows under group labels), `space-2` round the list,
//!   scrolling between the rules.
//! - **Footer:** the hints in `caption` `text-muted` with key caps ("↑ ↓ to move · ↵ to open
//!   · esc to close"), padded `space-2` × `space-4`, a rule above.
//!
//! It rises 4 px as it fades in (row 8). Choosing a result closes it at once
//! ([`QuickSwitcher::close_now`]); Esc or a press outside fades it out. Focus starts in the
//! field ([`QuickSwitcher::focus_first`]), Tab and F6 stay inside, and focus goes back to
//! what opened it as it closes (its [`Slot`](super::Slot)). Screen readers hear a dialog named
//! by [`QuickSwitcher::new`]'s name.
//!
//! What it finds, and the keys that move through the rows, are the owner's (the search
//! feature's): this draws the panel.

mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement as _, Pixels, Render, Role, ScrollHandle, SharedString, Styled as _, Window, div,
};

use super::surface::{max_height, rule, surface};
use super::{Kind, Layer, Overlay, Place, Shown, dismisser};
use crate::motion::choreography;
use crate::responsive::{SizeClass, WindowClass};
use crate::scroll::scroll_area;
use crate::shortcuts::key_cap;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The footer's hints, each its key caps and its words (§9.9).
pub const HINTS: [(&[&str], &str); 3] = [
    (&["↑", "↓"], "to move"),
    (&["↵"], "to open"),
    (&["esc"], "to close"),
];

/// The quick switcher's panel. Build it with [`QuickSwitcher::new`] in a
/// [`Slot`](super::Slot)'s `open`, with [`Kind::Dialog`].
pub struct QuickSwitcher {
    name: SharedString,
    field: Option<Draw>,
    body: Option<Draw>,
    first: Option<FocusHandle>,
    shown: Shown,
    container: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for QuickSwitcher {}

impl Focusable for QuickSwitcher {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for QuickSwitcher {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The field.
    fn first_focus(&self, _: &App) -> FocusHandle {
        self.first.clone().unwrap_or_else(|| self.container.clone())
    }
}

impl QuickSwitcher {
    /// The panel, named `name` ("Quick switcher": what screen readers call it).
    pub fn new(name: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            name: name.into(),
            field: None,
            body: None,
            first: None,
            shown: Shown::new(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    /// What its field row draws, each time it renders (a frameless search editor).
    #[must_use]
    pub fn field(mut self, field: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.field = Some(Rc::new(field));
        self
    }

    /// What its results draw, each time it renders.
    #[must_use]
    pub fn body(mut self, body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.body = Some(Rc::new(body));
        self
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn focus_first(mut self, handle: &FocusHandle) -> Self {
        self.first = Some(handle.clone());
        self
    }

    /// The results' scroll, so the owner can keep the keyboard's row in view.
    #[must_use]
    pub const fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// A result was chosen: it closes at once, with no exit (row 8: what opens is the
    /// feedback).
    pub fn close_now(&mut self, cx: &mut Context<Self>) {
        self.shown.close_now();
        cx.emit(DismissEvent);
    }
}

/// What the panel holds.
pub(super) struct Parts {
    pub field: Option<AnyElement>,
    pub body: Option<AnyElement>,
    pub width: Pixels,
    pub max_height: Pixels,
    /// The results scroll through this (a still's don't scroll).
    pub scroll: Option<ScrollHandle>,
}

/// The footer: each hint's key caps, then its words; the hints `space-3` apart.
fn footer(theme: &Theme) -> impl IntoElement {
    let s = &theme.space;
    let hints = HINTS.iter().map(|(keys, words)| {
        div()
            .flex()
            .items_center()
            .gap(s.s1)
            .children(keys.iter().map(|k| key_cap(*k)))
            .child(*words)
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(s.s3)
        .px(s.s4)
        .py(s.s2)
        .type_style(&theme.text.caption)
        .text_color(theme.colors.text_muted)
        .children(hints)
}

/// The panel: the field, the results between rules, the footer.
pub(super) fn panel(p: Parts, theme: &Theme) -> gpui::Div {
    let s = &theme.space;
    // The editor insets its text by `space-3`; the row adds the rest of `space-4`.
    let field = div().flex_none().px(s.s4 - s.s3).py(s.s1).children(p.field);
    let results = div().flex().flex_col().p(s.s2).children(p.body);
    let body = match p.scroll {
        Some(handle) => div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                scroll_area("switcher-results")
                    .track(&handle)
                    .contain()
                    .child(results),
            )
            .into_any_element(),
        None => results.into_any_element(),
    };
    surface(Kind::Dialog, theme)
        .flex()
        .flex_col()
        .w(p.width)
        .max_h(p.max_height)
        .rounded(theme.radius.xl)
        .child(field)
        .child(rule(theme))
        .child(body)
        .child(rule(theme))
        .child(footer(theme))
}

/// Its width in this window: `size-dialog-lg`, or the window less its margins when compact.
fn width(window: &Window, cx: &App, theme: &Theme) -> Pixels {
    if WindowClass::of(window, cx).width == SizeClass::Compact {
        window.viewport_size().width - theme.layout.compact_dialog_margin * 2.
    } else {
        theme.size.dialog_lg
    }
}

impl Render for QuickSwitcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::quick_switcher(&theme.motion);
        let stage = self.shown.stage(Kind::Dialog, &entrance, window, cx);
        let field = self.field.clone().map(|draw| draw(window, cx));
        let body = self.body.clone().map(|draw| draw(window, cx));
        let parts = Parts {
            field,
            body,
            width: width(window, cx, &theme),
            max_height: max_height(window, &theme),
            scroll: Some(self.scroll.clone()),
        };
        Layer::new(
            "quick-switcher",
            Kind::Dialog,
            &self.shown,
            &self.container,
            dismisser(cx),
        )
        .place(Place::Upper)
        .role(Role::Dialog, self.name.clone())
        .child(panel(parts, &theme))
        .render(&stage, window, cx)
    }
}
