//! The one way the kit makes a surface pressable (§10). Every clickable
//! component ([`crate::list_item`], [`crate::card`], [`crate::chip`],
//! [`crate::link`], [`crate::segmented`], [`crate::swatch`]) wires its
//! states here, so they all answer the pointer and the keyboard alike:
//!
//! - **hover:** a state layer (or the component's own deeper step);
//! - **pressed:** one step deeper than hover;
//! - **keyboard focus:** the focus ring (`ring-focus`), inside the surface
//!   so nothing covers or clips it, over an opaque fill;
//! - **disabled:** 40 % opacity, `not-allowed`, no states, clicks ignored;
//!   screen readers still find it and hear it is unavailable.
//!
//! Features never style these states by hand: `cargo xtask
//! check-boundaries` rejects `.hover(` / `.active(` / `.on_click(` on raw
//! elements outside the kit.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, CursorStyle, Div, FocusHandle, Hsla, InteractiveElement, Stateful,
    StatefulInteractiveElement, Styled, Window,
};

use crate::{FocusGlow, Theme};

pub(crate) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// How a pressable surface answers the pointer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Feel {
    /// Fill on hover.
    pub hover: Hsla,
    /// Fill while held.
    pub pressed: Hsla,
    /// Border on hover, for outlined surfaces (cards, chips).
    pub hover_border: Option<Hsla>,
    /// The fill under the focus ring (made opaque over `bg-app`).
    pub glow_on: Hsla,
    /// Text links: hover underlines and pressing dims, with no fill.
    pub text: bool,
}

impl Feel {
    /// A surface with no fill of its own: the translucent state layers, so
    /// it works on any surface.
    pub fn layer(theme: &Theme) -> Self {
        let c = theme.colors;
        Self {
            hover: c.bg_hover,
            pressed: c.bg_pressed,
            hover_border: None,
            glow_on: c.bg_hover,
            text: false,
        }
    }

    /// Inline text (a link, a name): underlined on hover, dimmed while held.
    pub fn text(theme: &Theme) -> Self {
        Self {
            text: true,
            ..Self::layer(theme)
        }
    }

    /// A surface already showing `fill` (selected, current, a filled chip):
    /// hover keeps the fill, pressing deepens it.
    pub fn on(fill: Hsla, theme: &Theme) -> Self {
        Self {
            hover: fill,
            pressed: deeper(fill, theme),
            hover_border: None,
            glow_on: fill,
            text: false,
        }
    }
}

/// `fill`, one pressed step deeper: an opaque fill takes the pressed layer;
/// a translucent one (a state layer, dark mode's selected tint) gets denser,
/// because laying a layer of the same hue over it would not show.
pub(crate) fn deeper(fill: Hsla, theme: &Theme) -> Hsla {
    if fill.a >= 0.99 {
        fill.blend(theme.colors.bg_pressed)
    } else {
        Hsla {
            a: (fill.a * 1.6).min(1.0),
            ..fill
        }
    }
}

/// What every pressable component holds besides its look.
#[derive(Default)]
pub(crate) struct Press {
    pub focus: Option<FocusHandle>,
    pub disabled: bool,
    pub on_click: Option<OnClick>,
}

impl Press {
    /// Applies the states to `base` (call once, from `render`).
    pub fn wire(self, mut base: Stateful<Div>, feel: Feel, theme: &Theme) -> Stateful<Div> {
        let disabled = self.disabled;
        base = base.a11y_synthetic_children(move |b| {
            if disabled {
                b.parent_node().set_disabled();
            }
        });
        if disabled {
            // Not focusable, so Tab skips it; screen readers still list it.
            return base.opacity(0.4).cursor(CursorStyle::OperationNotAllowed);
        }
        if let Some(focus) = &self.focus {
            base = base.track_focus(focus).focus_glow_on(theme, feel.glow_on);
        }
        let Feel {
            hover,
            pressed,
            hover_border,
            text,
            ..
        } = feel;
        base = if text {
            base.cursor_pointer()
                .hover(|s| s.underline())
                .active(|s| s.opacity(0.7))
        } else {
            base.cursor_pointer()
                .hover(move |s| {
                    let s = s.bg(hover);
                    match hover_border {
                        Some(border) => s.border_color(border),
                        None => s,
                    }
                })
                .active(move |s| s.bg(pressed))
        };
        if let Some(handler) = self.on_click {
            base = base.on_click(move |e, w, cx| handler(e, w, cx));
        }
        base
    }
}

/// Makes a kit component a div underneath: callers style it, add children
/// and ARIA as on any element. Its own `on_click` (an inherent method)
/// respects disabled.
macro_rules! pressable_element {
    ($t:ty) => {
        impl gpui::Styled for $t {
            fn style(&mut self) -> &mut gpui::StyleRefinement {
                gpui::Styled::style(&mut self.base)
            }
        }

        impl gpui::InteractiveElement for $t {
            fn interactivity(&mut self) -> &mut gpui::Interactivity {
                self.base.interactivity()
            }
        }

        impl gpui::StatefulInteractiveElement for $t {}

        impl gpui::ParentElement for $t {
            fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
                self.base.extend(elements);
            }
        }

        impl $t {
            /// Runs on a click, or Enter / Space while focused, unless
            /// disabled.
            #[must_use]
            pub fn on_click(
                mut self,
                handler: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
            ) -> Self {
                self.press.on_click = Some(std::rc::Rc::new(handler));
                self
            }

            /// Takes keyboard focus through `focus` (a Tab stop or a roving
            /// list's handle) and shows the focus ring.
            #[must_use]
            pub fn focusable(mut self, focus: &gpui::FocusHandle) -> Self {
                self.press.focus = Some(focus.clone());
                self
            }

            /// Unavailable: dimmed, out of the Tab order, clicks ignored.
            #[must_use]
            pub fn disabled(mut self, disabled: bool) -> Self {
                self.press.disabled = disabled;
                self
            }
        }
    };
}

pub(crate) use pressable_element;
