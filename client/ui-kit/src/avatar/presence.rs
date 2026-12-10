//! Presence (docs/04 §9.7 "Presence"): a mark at an avatar's bottom-right, sized by §4's table,
//! with a ring in the colour of the surface behind it. Never colour alone: each presence has its
//! own shape, and its word is in the person's accessible name ("Mei Chen, online").
//!
//! | Presence | `round` | `square` | Colour |
//! |---|---|---|---|
//! | Online | filled circle | filled square | `presence-online` |
//! | Away | crescent | a square with its top-left half cut away | `presence-idle` |
//! | Do not disturb | circle with a bar across it | square with a bar across it | `presence-dnd` |
//! | Offline | hollow ring | hollow square | `presence-offline` |
//!
//! The shape is the identity's `presence-shape` variant; square marks take `corner-presence`
//! (round is the same token at its full fraction). Drawn by the kit, not icons: quads, and for
//! Away one small filled path. A presence change swaps the mark at once (§7.3 row 50).

use gpui::{
    App, Bounds, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, px,
};

use super::ground::{Ground, cut};
use super::size::{AvatarSize, presence_for};
use crate::tokens::{PresenceShape, PresenceSize};
use crate::{ActiveTheme as _, Theme};

/// Someone's presence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Presence {
    Online,
    /// Away (idle).
    Idle,
    DoNotDisturb,
    #[default]
    Offline,
}

impl Presence {
    pub const ALL: [Self; 4] = [Self::Online, Self::Idle, Self::DoNotDisturb, Self::Offline];

    /// The word for it on its own: a menu item, a tooltip ("Away").
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::Idle => "Away",
            Self::DoNotDisturb => "Do not disturb",
            Self::Offline => "Offline",
        }
    }

    /// The word after a name, as screen readers hear it ("Mei Chen, online").
    #[must_use]
    pub const fn spoken(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "away",
            Self::DoNotDisturb => "do not disturb",
            Self::Offline => "offline",
        }
    }

    /// Its colour.
    #[must_use]
    pub const fn color(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Online => c.presence_online,
            Self::Idle => c.presence_idle,
            Self::DoNotDisturb => c.presence_dnd,
            Self::Offline => c.presence_offline,
        }
    }

    /// Its colour's token name, as the contrast pairs write it.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Online => "presence-online",
            Self::Idle => "presence-idle",
            Self::DoNotDisturb => "presence-dnd",
            Self::Offline => "presence-offline",
        }
    }
}

/// The mark and its ring, `size.badge + 2 × size.ring` across: the ring is the box's fill in
/// `ground`'s colour (following a row's hover and press when `in_row`), the mark centred in it.
/// The box takes `id` (the row's pressed state is kept in it).
pub(crate) fn ringed(
    id: impl Into<ElementId>,
    presence: Presence,
    size: PresenceSize,
    ground: Ground,
    in_row: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let outer = size.badge + size.ring * 2.;
    let ring = cut(div().id(id), ground, in_row, theme)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(outer)
        .rounded(theme.corner.presence.radius(outer));
    ring.child(shape(presence, size.badge, ground, in_row, theme))
}

/// The mark alone, `side` across, in the identity's shape. A cut (the bar of Do not disturb)
/// is in `ground`'s colour.
fn shape(presence: Presence, side: Pixels, ground: Ground, in_row: bool, theme: &Theme) -> Div {
    let color = presence.color(theme);
    let radius = theme.corner.presence.radius(side);
    let mark = div().flex_none().size(side).rounded(radius);
    match presence {
        Presence::Online => mark.bg(color),
        Presence::Offline => mark.border(side * HOLLOW).border_color(color),
        Presence::DoNotDisturb => mark.bg(color).flex().items_center().justify_center().child(
            cut(div().id("bar"), ground, in_row, theme)
                .w(side * BAR_WIDTH)
                .h(side * BAR_HEIGHT)
                .rounded_full(),
        ),
        Presence::Idle => {
            let round = theme.variants.presence_shape == PresenceShape::Round;
            mark.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let outline = if round {
                            crescent(bounds)
                        } else {
                            half_square(bounds)
                        };
                        let mut path = PathBuilder::fill();
                        path.add_polygon(&outline, true);
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    },
                )
                .size_full(),
            )
        }
    }
}

/// A hollow mark's edge, as a share of its side.
const HOLLOW: f32 = 0.25;
/// The bar of Do not disturb, as shares of the mark's side.
const BAR_WIDTH: f32 = 0.625;
const BAR_HEIGHT: f32 = 0.25;
/// The crescent: a disc less a disc `CUT_RADIUS` of its radius, moved `CUT_SHIFT` of its radius
/// up and left. Only the crescent is painted: the bite shows the ring's fill below.
const CUT_RADIUS: f32 = 0.8;
const CUT_SHIFT: f32 = 0.45;
/// Points along the crescent's outer and inner edges.
const OUTER_STEPS: u16 = 18;
const INNER_STEPS: u16 = 12;

/// The crescent's outline in `bounds` (a square): the mark's disc less the bite at its top-left.
fn crescent(bounds: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    let r = f32::from(bounds.size.width) / 2.;
    let (cx, cy) = (
        f32::from(bounds.origin.x) + r,
        f32::from(bounds.origin.y) + r,
    );
    let (rho, shift) = (r * CUT_RADIUS, r * CUT_SHIFT);
    // The bite's centre, `d` from the disc's, toward the top-left (`toward`).
    let d = shift * std::f32::consts::SQRT_2;
    let toward = (-1.0f32).atan2(-1.0);
    // Where the two circles cross: `a` along `toward`, at ±`alpha` about it on the disc.
    let a = (r * r - rho * rho + d * d) / (2. * d);
    let alpha = (a / r).clamp(-1., 1.).acos();
    let at = |cx: f32, cy: f32, radius: f32, angle: f32| {
        point(px(cx + radius * angle.cos()), px(cy + radius * angle.sin()))
    };
    let mut out = Vec::with_capacity(usize::from(OUTER_STEPS + INNER_STEPS) + 2);
    // The outer edge, the long way round from one crossing to the other (through the
    // bottom-right).
    let sweep = std::f32::consts::TAU - 2. * alpha;
    for i in 0..=OUTER_STEPS {
        let t = f32::from(i) / f32::from(OUTER_STEPS);
        out.push(at(cx, cy, r, toward + alpha + sweep * t));
    }
    // The inner edge, back along the bite's circle, the short way (inside the disc).
    let (bx, by) = (cx - shift, cy - shift);
    let angle_of = |p: Point<Pixels>| (f32::from(p.y) - by).atan2(f32::from(p.x) - bx);
    let end = at(cx, cy, r, toward + alpha + sweep);
    let start = at(cx, cy, r, toward + alpha);
    let (from, to) = (angle_of(end), angle_of(start));
    let mut turn = to - from;
    if turn > std::f32::consts::PI {
        turn -= std::f32::consts::TAU;
    } else if turn < -std::f32::consts::PI {
        turn += std::f32::consts::TAU;
    }
    for i in 1..INNER_STEPS {
        let t = f32::from(i) / f32::from(INNER_STEPS);
        out.push(at(bx, by, rho, from + turn * t));
    }
    out
}

/// A square with its top-left half cut away: the bottom-right triangle of `bounds`.
fn half_square(bounds: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    vec![
        bounds.top_right(),
        bounds.bottom_right(),
        bounds.bottom_left(),
    ]
}

/// A presence mark on its own (the presence picker's 12 px marks, a status line): the mark for
/// an avatar of `size` with its ring in `ground`. Build it with [`presence_mark`].
#[derive(IntoElement)]
pub struct PresenceMark {
    presence: Presence,
    size: AvatarSize,
    ground: Ground,
    in_row: bool,
    readable: Option<ElementId>,
}

/// `presence`'s mark at the size an avatar of `size-avatar-32` takes (12 px, as the presence
/// picker draws it), decorative: the row or the person beside it says the word.
#[must_use]
pub const fn presence_mark(presence: Presence) -> PresenceMark {
    PresenceMark {
        presence,
        size: AvatarSize::S32,
        ground: Ground::App,
        in_row: false,
        readable: None,
    }
}

impl PresenceMark {
    /// The mark an avatar of `size` would carry.
    #[must_use]
    pub const fn for_avatar(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// The surface it sits on (the ring's colour).
    #[must_use]
    pub const fn on(mut self, ground: Ground) -> Self {
        self.ground = ground;
        self
    }

    /// Inside a row (the presence picker's): the ring follows the row's hover and press, so the
    /// cut stays clean on a hovered or pressed row.
    #[must_use]
    pub const fn in_row(mut self) -> Self {
        self.in_row = true;
        self
    }

    /// Heard on its own, as an image named by its word ("Away"), with element `id`: for a mark
    /// with no words beside it.
    #[must_use]
    pub fn readable(mut self, id: impl Into<ElementId>) -> Self {
        self.readable = Some(id.into());
        self
    }
}

impl RenderOnce for PresenceMark {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let size = presence_for(self.size.of(theme), theme);
        let readable = self.readable.is_some();
        let id = self.readable.unwrap_or_else(|| "presence".into());
        let mark = ringed(id, self.presence, size, self.ground, self.in_row, theme);
        if readable {
            mark.role(Role::Image)
                .aria_label(SharedString::new_static(self.presence.word()))
                .into_any_element()
        } else {
            mark.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::Size;

    use super::*;
    fn square(side: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(10.), px(20.)),
            size: Size {
                width: px(side),
                height: px(side),
            },
        }
    }

    #[test]
    fn every_presence_has_its_own_word() {
        let words: Vec<_> = Presence::ALL.iter().map(|p| p.word()).collect();
        assert_eq!(words, ["Online", "Away", "Do not disturb", "Offline"]);
        for presence in Presence::ALL {
            assert_eq!(presence.spoken(), presence.word().to_lowercase());
        }
    }

    #[test]
    fn the_crescent_is_the_disc_less_its_bite() {
        for side in [8., 10., 12., 14., 18.] {
            let b = square(side);
            let r = side / 2.;
            let (cx, cy) = (10. + r, 20. + r);
            let (bx, by) = (cx - r * CUT_SHIFT, cy - r * CUT_SHIFT);
            for p in crescent(b) {
                let (x, y) = (f32::from(p.x), f32::from(p.y));
                let from_centre = (x - cx).hypot(y - cy);
                assert!(from_centre <= r + 1e-3, "{side}: inside the disc");
                let from_bite = (x - bx).hypot(y - by);
                assert!(
                    from_bite >= r * CUT_RADIUS - 1e-3,
                    "{side}: outside the bite"
                );
            }
            // The bottom-right point of the disc is on the crescent's outer edge.
            let far = crescent(b).iter().any(|p| {
                let (x, y) = (f32::from(p.x), f32::from(p.y));
                (x - cx - r * 0.707).abs() < 0.6 && (y - cy - r * 0.707).abs() < 0.6
            });
            assert!(far, "{side}: the crescent faces down-right");
        }
    }

    #[test]
    fn the_square_away_mark_keeps_its_bottom_right_half() {
        let b = square(12.);
        assert_eq!(
            half_square(b),
            [b.top_right(), b.bottom_right(), b.bottom_left()]
        );
    }
}
