//! The one way the kit makes a surface pressable (§10). Every clickable
//! component ([`crate::list_item`], [`crate::card`], [`crate::chip`],
//! [`crate::link`], [`crate::segmented`], [`crate::swatch`]) wires its
//! states here, so they all answer the pointer and the keyboard alike:
//!
//! - **hover:** a state layer (or the component's own deeper step),
//!   fading in and out over `duration-instant`;
//! - **pressed:** one step deeper than hover, at once; letting go fades
//!   back over `duration-instant`;
//! - **keyboard focus:** the focus ring (`ring-focus`), inside the surface
//!   so nothing covers or clips it, over an opaque fill;
//! - **disabled:** 40 % opacity, `not-allowed`, no states, clicks ignored;
//!   screen readers still find it and hear it is unavailable.
//!
//! Features never style these states by hand: `cargo xtask
//! check-boundaries` rejects `.hover(` / `.active(` / `.on_click(` on raw
//! elements outside the kit.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, ClickEvent, CursorStyle, Div, Fill, FocusHandle, Hsla, InteractiveElement, MouseButton,
    Rgba, Stateful, StatefulInteractiveElement, Styled, Window,
};

use crate::{FocusGlow, Theme, motion};

pub(crate) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub(crate) type OnHover = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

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

/// One state of a surface (hovered, held), on or off, easing between.
#[derive(Debug, Default, Clone, Copy)]
struct Level {
    on: bool,
    /// Where it was when it last changed.
    from: f32,
    /// When it last changed; `None` once there (or under reduce motion).
    since: Option<Instant>,
}

impl Level {
    fn at(&self, now: Instant) -> f32 {
        let to = if self.on { 1.0 } else { 0.0 };
        let Some(since) = self.since else {
            return to;
        };
        let p = now.saturating_duration_since(since).as_secs_f32() / motion::INSTANT.as_secs_f32();
        if p >= 1.0 {
            to
        } else {
            self.from + (to - self.from) * motion::EASE_STANDARD.at(p)
        }
    }

    fn moving(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now < since + motion::INSTANT)
    }

    /// Turns on or off from where it is now; `at_once` jumps.
    fn set(&mut self, on: bool, now: Instant, at_once: bool) {
        if on != self.on {
            self.from = self.at(now);
            self.on = on;
            self.since = (!at_once).then_some(now);
        }
    }
}

/// A surface's hover and its letting go, kept between frames.
#[derive(Debug, Default)]
struct Eased {
    hover: Level,
    held: Level,
}

/// What every pressable component holds besides its look.
#[derive(Default)]
pub(crate) struct Press {
    pub focus: Option<FocusHandle>,
    pub disabled: bool,
    pub on_click: Option<OnClick>,
    /// The caller's own hover listener (GPUI takes one per element).
    pub on_hover: Option<OnHover>,
}

impl Press {
    /// Applies the states to `base` (call once, from `render`).
    pub fn wire(
        self,
        mut base: Stateful<Div>,
        feel: Feel,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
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
            if let Some(listener) = self.on_hover {
                base = base.on_hover(move |on, w, cx| listener(on, w, cx));
            }
            base.cursor_pointer()
                .hover(|s| s.underline())
                .active(|s| s.opacity(0.7))
        } else {
            let id = base
                .interactivity()
                .element_id
                .clone()
                .expect("a pressable surface has an id");
            eased(id, window, cx)
                .apply(base, hover, pressed, hover_border, self.on_hover)
                .cursor_pointer()
                .active(move |s| s.bg(pressed))
        };
        if let Some(handler) = self.on_click {
            base = base.on_click(move |e, w, cx| handler(e, w, cx));
        }
        base
    }
}

/// A surface's hover and its letting go, as they stand this frame (§7.3:
/// `duration-instant`). Asks for frames while either moves.
pub(crate) struct EasedNow {
    state: gpui::Entity<Eased>,
    /// 0 at rest, 1 hovered.
    pub hover: f32,
    /// 1 just let go of, easing to 0.
    held: f32,
}

/// The eased states of the surface `id` (kept between frames while it is
/// drawn).
pub(crate) fn eased(id: gpui::ElementId, window: &mut Window, cx: &mut App) -> EasedNow {
    let state = window.use_keyed_state(id, cx, |_, _| Eased::default());
    let now = cx.background_executor().now();
    let (hover, held, moving) = {
        let s = state.read(cx);
        (
            s.hover.at(now),
            s.held.at(now),
            s.hover.moving(now) || s.held.moving(now),
        )
    };
    if moving {
        window.request_animation_frame();
    }
    EasedNow { state, hover, held }
}

/// `a` towards `b` by `t` (0 to 1), through RGB; a clear `a` takes `b`'s
/// colour, so fading from nothing never passes through black.
pub(crate) fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let a = if a.a <= 0.0 { Hsla { a: 0.0, ..b } } else { a };
    let (x, y) = (a.to_rgb(), b.to_rgb());
    let lerp = |p: f32, q: f32| p + (q - p) * t;
    Rgba {
        r: lerp(x.r, y.r),
        g: lerp(x.g, y.g),
        b: lerp(x.b, y.b),
        a: lerp(x.a, y.a),
    }
    .into()
}

impl EasedNow {
    /// Eases `el` from its own fill (and border) to `hover`, and from
    /// `pressed` back after a press, and listens for both (`also` hears
    /// hovers too). Pressing itself shows at once: give `el` an `active`
    /// style with `pressed`.
    pub fn apply(
        self,
        mut el: Stateful<Div>,
        hover: Hsla,
        pressed: Hsla,
        hover_border: Option<Hsla>,
        also: Option<OnHover>,
    ) -> Stateful<Div> {
        let Self {
            state,
            hover: h,
            held,
        } = self;
        let style = el.style();
        let rest = match &style.background {
            Some(Fill::Color(bg)) => bg.as_solid(),
            None => None,
        }
        .unwrap_or_default();
        let rest_border = style.border_color.unwrap_or_default();
        if h > 0.0 || held > 0.0 {
            el = el.bg(mix(mix(rest, hover, h), pressed, held));
        }
        if let Some(border) = hover_border
            && h > 0.0
        {
            el = el.border_color(mix(rest_border, border, h));
        }
        let hovered = state.clone();
        let down = state.clone();
        let up = state.clone();
        let up_out = state;
        let let_go = |state: &gpui::Entity<Eased>, cx: &mut App| {
            let now = cx.background_executor().now();
            let still = cx.reduce_motion();
            state.update(cx, |s, cx| {
                if s.held.on {
                    s.held.set(false, now, still);
                    cx.notify();
                }
            });
        };
        el.on_hover(move |&on, window, cx| {
            let now = cx.background_executor().now();
            let still = cx.reduce_motion();
            hovered.update(cx, |s, cx| {
                s.hover.set(on, now, still);
                cx.notify();
            });
            if let Some(also) = &also {
                also(&on, window, cx);
            }
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            let now = cx.background_executor().now();
            down.update(cx, |s, _| s.held.set(true, now, true));
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| let_go(&up, cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| let_go(&up_out, cx))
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

            /// Runs when the pointer comes onto (`true`) or leaves it.
            #[must_use]
            pub fn on_hover(
                mut self,
                listener: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
            ) -> Self {
                self.press.on_hover = Some(std::rc::Rc::new(listener));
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::hsla;

    use super::*;

    #[test]
    fn hover_eases_in_and_out_from_wherever_it_is() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut hover = Level::default();
        hover.set(true, t0, false);
        assert_eq!(hover.at(t0), 0.0);
        let mid = hover.at(ms(40));
        assert!(mid > 0.0 && mid < 1.0, "on its way: {mid}");
        assert!(hover.moving(ms(40)));
        assert_eq!(hover.at(ms(80)), 1.0);
        assert!(!hover.moving(ms(80)));
        // Leaving half way in turns back from there, not from fully on.
        let mut back = Level::default();
        back.set(true, t0, false);
        let reached = back.at(ms(40));
        back.set(false, ms(40), false);
        assert_eq!(back.at(ms(40)), reached);
        assert_eq!(back.at(ms(120)), 0.0);
    }

    #[test]
    fn reduce_motion_and_presses_jump() {
        let t0 = Instant::now();
        let mut level = Level::default();
        level.set(true, t0, true);
        assert_eq!(level.at(t0), 1.0);
        assert!(!level.moving(t0));
    }

    #[test]
    fn colours_mix_through_rgb_and_from_clear_without_black() {
        let blue = hsla(0.66, 0.8, 0.5, 1.0);
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        assert_eq!(mix(white, blue, 0.0), white);
        assert_eq!(mix(white, blue, 1.0), blue);
        let half = mix(white, blue, 0.5).to_rgb();
        let (w, b) = (white.to_rgb(), blue.to_rgb());
        assert!((half.b - (w.b + b.b) / 2.0).abs() < 1e-3);
        // From nothing: the hover colour itself, half as dense.
        let layer = hsla(0.6, 0.1, 0.2, 0.08);
        let faded = mix(Hsla::default(), layer, 0.5).to_rgb();
        let target = layer.to_rgb();
        assert!((faded.r - target.r).abs() < 1e-3, "no darkening");
        assert!((faded.a - 0.04).abs() < 1e-3);
    }
}
