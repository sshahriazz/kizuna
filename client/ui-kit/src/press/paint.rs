//! The state order as data: what each layer paints ([`Paint`]), what a component asks for
//! ([`Layers`]) and what it looks like in each interaction state ([`Looks`]). Pure: no window,
//! so the order is tested without one.

use gpui::{BoxShadow, Hsla, Rgba};

use crate::Theme;
use crate::theme::Elevation;

/// Which shadow tokens a surface draws (docs/04 §4.1). Resolved against the theme only when
/// the element is built, so a component never holds a shadow list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Shadow {
    #[default]
    None,
    /// A level's shadow (`shadow-0` … `shadow-4`).
    Elevation(Elevation),
    /// Primary, secondary and danger buttons at rest (`shadow-button`).
    Button,
    /// A pressed button: flattened, never sunk (`shadow-pressed`).
    Pressed,
    /// The composer (`shadow-composer`).
    Composer,
    /// A sticker (`shadow-sticker`).
    Sticker,
}

impl Shadow {
    /// The theme's shadows for this token (built once per theme).
    #[must_use]
    pub fn of(self, theme: &Theme) -> &[BoxShadow] {
        let set = &theme.shadow;
        match self {
            Self::None => &[],
            Self::Elevation(level) => theme.elevation(level),
            Self::Button => &set.button,
            Self::Pressed => &set.pressed,
            Self::Composer => &set.composer,
            Self::Sticker => &set.sticker,
        }
    }
}

/// What one layer of the state order paints. `None` leaves the layer below showing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Paint {
    pub fill: Option<Hsla>,
    /// The edge's colour. A state never changes an edge's width (§10.1): a component whose
    /// states draw an edge gives it its width at rest.
    pub edge: Option<Hsla>,
    /// Text and icons.
    pub content: Option<Hsla>,
    pub shadow: Option<Shadow>,
}

impl Paint {
    /// Nothing: every layer below shows through.
    pub const CLEAR: Self = Self {
        fill: None,
        edge: None,
        content: None,
        shadow: None,
    };

    #[must_use]
    pub const fn fill(self, fill: Hsla) -> Self {
        Self {
            fill: Some(fill),
            ..self
        }
    }

    #[must_use]
    pub const fn edge(self, edge: Hsla) -> Self {
        Self {
            edge: Some(edge),
            ..self
        }
    }

    #[must_use]
    pub const fn content(self, content: Hsla) -> Self {
        Self {
            content: Some(content),
            ..self
        }
    }

    #[must_use]
    pub const fn shadow(self, shadow: Shadow) -> Self {
        Self {
            shadow: Some(shadow),
            ..self
        }
    }

    /// `above` painted over this: what it sets replaces what is here. The rule for the value
    /// state and for disabled.
    #[must_use]
    pub fn then(self, above: Self) -> Self {
        Self {
            fill: above.fill.or(self.fill),
            edge: above.edge.or(self.edge),
            content: above.content.or(self.content),
            shadow: above.shadow.or(self.shadow),
        }
    }

    /// A state layer laid over this: its fill is composited over the fill below (a
    /// translucent `bg-hover` shows on any fill; an opaque `-hover` fill replaces it), and
    /// the rest replace.
    #[must_use]
    pub fn layer(self, state: Self) -> Self {
        Self {
            fill: match state.fill {
                Some(layer) => Some(over(self.fill, layer)),
                None => self.fill,
            },
            ..self.then(Self {
                fill: None,
                ..state
            })
        }
    }

    fn look(self) -> Look {
        Look {
            fill: self.fill,
            edge: self.edge,
            content: self.content,
            shadow: self.shadow.unwrap_or_default(),
            ring: false,
        }
    }
}

/// What a component asks the press core to paint, built in `render` from `cx.theme()`.
/// [`Layers::resolve`] paints them in the documented order (see [`crate::press`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Layers {
    /// 1. The component's own fill, edge, shadow and content.
    pub style: Paint,
    /// 2. The value state: selected, on, chosen, error, a tint. [`Paint::CLEAR`] when none.
    pub value: Paint,
    /// 3. The state layer under the pointer.
    pub hover: Paint,
    /// 3. Pressed: replaces hover's layer while the pointer is down. Its edge, content and
    ///    shadow fall back to hover's, since the pointer is still on the control.
    pub pressed: Paint,
    /// 6. Disabled's colours, painted last over 1, 2 and 4.
    pub disabled: Paint,
}

/// A surface in one interaction state, every layer applied.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    /// `None`: no fill of its own (the surface below shows).
    pub fill: Option<Hsla>,
    pub edge: Option<Hsla>,
    /// `None`: the text colour the surface inherits.
    pub content: Option<Hsla>,
    pub shadow: Shadow,
    /// 5. The keyboard focus ring (`ring-focus`), drawn inside, over the shadow.
    pub ring: bool,
}

impl Look {
    /// This look with keyboard focus (5): the ring over it, and a bordered control's edge in
    /// `focus-ring` too (§10.2).
    #[must_use]
    pub fn focused(self, theme: &Theme) -> Self {
        Self {
            edge: self.edge.map(|_| theme.colors.focus_ring),
            ring: true,
            ..self
        }
    }

    /// The shadow list to draw: the look's shadow, then the ring's inset layers on top.
    #[must_use]
    pub fn shadows(&self, theme: &Theme) -> Vec<BoxShadow> {
        let ring: &[BoxShadow] = if self.ring {
            &theme.shadow.ring_focus
        } else {
            &[]
        };
        let below = self.shadow.of(theme);
        let mut all = Vec::with_capacity(below.len() + ring.len());
        all.extend_from_slice(below);
        all.extend_from_slice(ring);
        all
    }
}

/// A surface's look in each interaction state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Looks {
    pub rest: Look,
    /// `None` while disabled (disabled removes the state layer and the ring).
    pub hover: Option<Look>,
    pub pressed: Option<Look>,
    pub focus: Option<Look>,
}

impl Layers {
    /// Paints the layers in order: the style (1), the value state (2), the state layer (3),
    /// the content in each (4), the focus ring (5), and disabled last (6), which removes 3
    /// and 5.
    #[must_use]
    pub fn resolve(&self, disabled: bool, theme: &Theme) -> Looks {
        let base = self.style.then(self.value);
        if disabled {
            return Looks {
                rest: base.then(self.disabled).look(),
                hover: None,
                pressed: None,
                focus: None,
            };
        }
        let held = base
            .then(Paint {
                fill: None,
                ..self.hover
            })
            .layer(self.pressed);
        let rest = base.look();
        Looks {
            rest,
            hover: Some(base.layer(self.hover).look()),
            pressed: Some(held.look()),
            focus: Some(rest.focused(theme)),
        }
    }
}

/// `layer` composited over `below` (source-over, straight alpha, through RGB). Over nothing
/// the layer is the fill; over a clear fill it keeps its own colour, so a layer never fades
/// through black.
#[must_use]
pub fn over(below: Option<Hsla>, layer: Hsla) -> Hsla {
    let Some(below) = below.filter(|b| b.a > 0.0) else {
        return layer;
    };
    if layer.a >= 1.0 {
        return layer;
    }
    if layer.a <= 0.0 {
        return below;
    }
    let (top, bottom) = (layer.to_rgb(), below.to_rgb());
    let a = top.a + bottom.a * (1.0 - top.a);
    let channel = |t: f32, b: f32| (t * top.a + b * bottom.a * (1.0 - top.a)) / a;
    Rgba {
        r: channel(top.r, bottom.r),
        g: channel(top.g, bottom.g),
        b: channel(top.b, bottom.b),
        a,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use gpui::hsla;

    use super::*;

    fn close(a: Hsla, b: Hsla) -> bool {
        let (a, b) = (a.to_rgb(), b.to_rgb());
        [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn layers_compose_over_any_fill_and_from_clear_without_black() {
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        let shade = hsla(0.6, 0.1, 0.2, 0.08);
        // Over nothing, or over a clear fill: the layer itself, not a darkened one.
        assert_eq!(over(None, shade), shade);
        assert_eq!(over(Some(gpui::transparent_black()), shade), shade);
        // Over an opaque fill: a step darker, still opaque.
        let hovered = over(Some(white), shade).to_rgb();
        let s = shade.to_rgb();
        assert!((hovered.a - 1.0).abs() < 1e-3);
        assert!((hovered.r - (s.r * 0.08 + 0.92)).abs() < 1e-3);
        // An opaque layer (a filled button's -hover fill) replaces.
        let solid = hsla(0.66, 0.8, 0.5, 1.0);
        assert_eq!(over(Some(white), solid), solid);
        // Over a translucent fill (a tint): denser, so the layer shows there too.
        let tint = hsla(0.66, 0.8, 0.5, 0.2);
        let both = over(Some(tint), shade);
        assert!(both.a > tint.a);
        assert!(!close(both, tint));
    }

    #[test]
    fn then_replaces_and_layer_composites() {
        let red = hsla(0.0, 1.0, 0.5, 1.0);
        let blue = hsla(0.66, 1.0, 0.5, 1.0);
        let shade = hsla(0.0, 0.0, 0.0, 0.1);
        let base = Paint::CLEAR.fill(red).edge(red).shadow(Shadow::Button);
        let replaced = base.then(Paint::CLEAR.fill(blue));
        assert_eq!(replaced.fill, Some(blue));
        assert_eq!(
            replaced.edge,
            Some(red),
            "what it doesn't set shows through"
        );
        let layered = base.layer(Paint::CLEAR.fill(shade).shadow(Shadow::Pressed));
        assert!(close(
            layered.fill.unwrap_or_default(),
            over(Some(red), shade)
        ));
        assert_eq!(
            layered.shadow,
            Some(Shadow::Pressed),
            "non-fill fields replace"
        );
        assert_eq!(
            base.layer(Paint::CLEAR),
            base,
            "an empty layer changes nothing"
        );
    }
}
