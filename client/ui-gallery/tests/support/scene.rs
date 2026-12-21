//! What a preview paints, read headlessly from the last frame (`Window::painted_quads`): each
//! fill with the colour it shows (laid over whatever is painted under it), and each edge with
//! the colour it shows against what its quad sits on. Colours are compared as 8-bit sRGB, the
//! way the contrast report writes them ([`kizuna_ui_kit::contrast`]).

use std::fmt;

use gpui::{Bounds, Hsla, Pixels, Quad, ScaledPixels};
use kizuna_ui_kit::contrast::composite;
use kizuna_ui_kit::tokens::{ColorSet, Hex};

/// Opaque black: what lies under the first layer of a stack (as in the kit's `layered`).
const BLACK: Hex = 0x0000_00ff;

/// How far two colours' channels may be apart and still be the same token (GPUI keeps colours
/// as floating-point HSLA; the press core lays state layers in floating point too).
const TOLERANCE: u32 = 2;

/// A rectangle in device pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Logical bounds (`debug_bounds`) in device pixels.
    pub fn of_logical(bounds: Bounds<Pixels>, scale: f32) -> Self {
        Self {
            x: f32::from(bounds.origin.x) * scale,
            y: f32::from(bounds.origin.y) * scale,
            w: f32::from(bounds.size.width) * scale,
            h: f32::from(bounds.size.height) * scale,
        }
    }

    fn of_scaled(bounds: &Bounds<ScaledPixels>) -> Self {
        Self {
            x: bounds.origin.x.0,
            y: bounds.origin.y.0,
            w: bounds.size.width.0,
            h: bounds.size.height.0,
        }
    }

    fn intersect(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = (self.x + self.w).min(other.x + other.w);
        let bottom = (self.y + self.h).min(other.y + other.h);
        Self {
            x,
            y,
            w: right - x,
            h: bottom - y,
        }
    }

    fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Inside `outer`, allowing for rounding.
    fn within(self, outer: Self) -> bool {
        self.x >= outer.x - 0.5
            && self.y >= outer.y - 0.5
            && self.x + self.w <= outer.x + outer.w + 0.5
            && self.y + self.h <= outer.y + outer.h + 0.5
    }

    /// The same rectangle, allowing for rounding.
    fn same(self, other: Self) -> bool {
        [
            (self.x, other.x),
            (self.y, other.y),
            (self.w, other.w),
            (self.h, other.h),
        ]
        .iter()
        .all(|(a, b)| (a - b).abs() < 0.5)
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.0}×{:.0} at {:.0},{:.0}",
            self.w, self.h, self.x, self.y
        )
    }
}

/// One fill or edge painted in a preview.
#[derive(Debug, Clone, Copy)]
pub struct Painted {
    /// The colour it shows, opaque.
    pub colour: Hex,
    /// What is painted under it (for an edge: what its quad sits on).
    pub under: Hex,
    /// An edge (a border), not a fill.
    pub edge: bool,
    /// For an edge: the fill of its own quad inside it, as shown (none: an outline only).
    pub inside: Option<Hex>,
    pub at: Rect,
}

/// A GPUI colour as `0xRRGGBBAA`.
pub fn hex(color: Hsla) -> Hex {
    let rgb = color.to_rgb();
    // In 0..=255 after the clamp.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (channel(rgb.r) << 24) | (channel(rgb.g) << 16) | (channel(rgb.b) << 8) | channel(rgb.a)
}

fn alpha(color: Hex) -> u32 {
    color & 0xff
}

/// `#rrggbb`.
pub fn show(color: Hex) -> String {
    format!("#{:06x}", color >> 8)
}

/// Whether two opaque colours are the same, allowing for rounding.
pub fn close(a: Hex, b: Hex) -> bool {
    [24, 16, 8]
        .iter()
        .all(|shift| ((a >> shift) & 0xff).abs_diff((b >> shift) & 0xff) <= TOLERANCE)
}

/// Whether `colour` is `fg` laid over `bg` at some opacity (0 to 1), within the tolerance.
pub fn between(bg: Hex, fg: Hex, colour: Hex) -> bool {
    let channel = |c: Hex, shift: u32| f64::from((c >> shift) & 0xff);
    let shifts = [24, 16, 8];
    // The opacity, read from the channel the two differ most in.
    let Some(&widest) = shifts.iter().max_by(|a, b| {
        let span = |s: u32| (channel(fg, s) - channel(bg, s)).abs();
        span(**a).total_cmp(&span(**b))
    }) else {
        return false;
    };
    let span = channel(fg, widest) - channel(bg, widest);
    if span.abs() < 1.0 {
        return close(bg, colour);
    }
    let t = ((channel(colour, widest) - channel(bg, widest)) / span).clamp(0.0, 1.0);
    shifts.iter().all(|&s| {
        let expected = channel(bg, s) + t * (channel(fg, s) - channel(bg, s));
        (channel(colour, s) - expected).abs() <= f64::from(TOLERANCE) + 0.5
    })
}

/// A colour by name: a colour token, or `#rrggbb`, a colour a person chose (a role's) that a
/// preview draws as given; `None` if it is neither.
pub fn colour(colors: &ColorSet<Hex>, name: &str) -> Option<Hex> {
    match name.strip_prefix('#') {
        Some(rgb) if rgb.len() == 6 => u32::from_str_radix(rgb, 16)
            .ok()
            .map(|rgb| (rgb << 8) | 0xff),
        Some(_) => None,
        None => colors.get(name).copied(),
    }
}

/// A stack of colours (see [`colour`]) written top first (`bg-hover@bg-raised`), laid over
/// opaque black; `None` if a name is not a colour.
pub fn stack(colors: &ColorSet<Hex>, stack: &str) -> Option<Hex> {
    let mut layers = stack.rsplit('@');
    let base = colour(colors, layers.next()?)?;
    layers.try_fold(composite(base, BLACK), |under, name| {
        Some(composite(colour(colors, name)?, under))
    })
}

/// The tokens `painted` could be: each one laid over what is under it, for the failure message.
pub fn names(colors: &ColorSet<Hex>, painted: &Painted) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = ColorSet::<Hex>::NAMES
        .iter()
        .copied()
        .filter(|name| {
            colors
                .get(name)
                .is_some_and(|c| close(composite(*c, painted.under), painted.colour))
        })
        .take(3)
        .collect();
    if found.is_empty() {
        found.push("no colour token");
    }
    found
}

/// Where a quad paints: its bounds within its content mask.
fn clipped(quad: &Quad) -> Rect {
    Rect::of_scaled(&quad.bounds).intersect(Rect::of_scaled(&quad.content_mask.bounds))
}

fn fill(quad: &Quad) -> Option<Hex> {
    quad.background
        .as_solid()
        .map(hex)
        .filter(|c| alpha(*c) > 0)
}

/// The colour shown at `point` by `quads` (in paint order), over black.
fn colour_at(quads: &[&Quad], point: (f32, f32)) -> Hex {
    for (i, quad) in quads.iter().enumerate().rev() {
        if let Some(color) = fill(quad)
            && clipped(quad).contains(point)
        {
            return composite(color, colour_at(&quads[..i], point));
        }
    }
    BLACK
}

/// Every fill and edge painted inside `frame` (device pixels) but the frame's own quad.
pub fn painted(quads: &[Quad], frame: Rect) -> Vec<Painted> {
    let mut quads: Vec<&Quad> = quads.iter().collect();
    quads.sort_by_key(|quad| quad.order);
    let mut out = Vec::new();
    for (i, quad) in quads.iter().enumerate() {
        let at = clipped(quad);
        if at.is_empty() || !at.within(frame) || at.same(frame) {
            continue;
        }
        let under = colour_at(&quads[..i], at.center());
        let inside = fill(quad).map(|color| composite(color, under));
        if let Some(colour) = inside {
            out.push(Painted {
                colour,
                under,
                edge: false,
                inside: None,
                at,
            });
        }
        let widths = &quad.border_widths;
        let edged = [widths.top, widths.right, widths.bottom, widths.left]
            .iter()
            .any(|w| w.0 > 0.0);
        let border = hex(quad.border_color);
        if edged && alpha(border) > 0 {
            out.push(Painted {
                colour: composite(border, under),
                under,
                edge: true,
                inside,
                at,
            });
        }
    }
    out
}
