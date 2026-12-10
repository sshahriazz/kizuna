//! Aiming at a submenu (docs/04 §9.9 *Menu*): on its way from a row to the submenu that row
//! opened, the pointer often crosses the rows below or above it. Those rows don't take the
//! highlight (which would close the submenu) while the pointer heads into the submenu: while
//! it stays inside the triangle between where it last was and the submenu's near edge. As
//! soon as a move leaves that triangle (it turned back, or stopped short and moved on), the
//! row under it takes over. No timer and no token: each move decides.
//!
//! A menu keeps one [`Aim`], tells it every pointer move over its rows ([`Aim::moved`]), and
//! asks [`Aim::heading_into`] before a hovered row closes the open submenu.

use std::cell::Cell;

use gpui::{Bounds, Pixels, Point};

/// Where the pointer last was over a menu's rows.
#[derive(Debug, Default)]
pub struct Aim {
    last: Cell<Option<Point<Pixels>>>,
}

impl Aim {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Notes that the pointer is at `at` (every move over the rows, after the rows heard it).
    pub fn moved(&self, at: Point<Pixels>) {
        self.last.set(Some(at));
    }

    /// Forgets the pointer (it left the menu, or the submenu closed).
    pub fn forget(&self) {
        self.last.set(None);
    }

    /// Whether the pointer, now at `at`, is heading into `submenu` (where the open submenu was
    /// drawn): inside the triangle from its last place to the submenu's near edge. Never
    /// before a first move, nor toward a submenu not drawn yet.
    #[must_use]
    pub fn heading_into(&self, at: Point<Pixels>, submenu: Bounds<Pixels>) -> bool {
        let Some(from) = self.last.get() else {
            return false;
        };
        if submenu.size.width <= Pixels::ZERO || at == from {
            return false;
        }
        // The edge that faces where the pointer came from.
        let near = if submenu.center().x >= from.x {
            submenu.left()
        } else {
            submenu.right()
        };
        let top = Point::new(near, submenu.top());
        let bottom = Point::new(near, submenu.bottom());
        in_triangle(at, [from, top, bottom])
    }
}

/// Whether `p` lies inside the triangle `t` (or on its edge).
#[must_use]
pub fn in_triangle(p: Point<Pixels>, t: [Point<Pixels>; 3]) -> bool {
    let side = |a: Point<Pixels>, b: Point<Pixels>| {
        let (ax, ay) = (a.x.as_f32(), a.y.as_f32());
        let (bx, by) = (b.x.as_f32(), b.y.as_f32());
        let (px, py) = (p.x.as_f32(), p.y.as_f32());
        (bx - ax) * (py - ay) - (by - ay) * (px - ax)
    };
    let d = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    let negative = d.iter().any(|&v| v < 0.0);
    let positive = d.iter().any(|&v| v > 0.0);
    !(negative && positive)
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    /// A submenu 200 × 160 to the right of a menu whose rows end at x = 300.
    fn submenu() -> Bounds<Pixels> {
        Bounds::new(point(px(304.), px(100.)), size(px(200.), px(160.)))
    }

    #[test]
    fn a_point_inside_or_on_the_triangle_is_in_it() {
        let t = [
            point(px(0.), px(0.)),
            point(px(10.), px(0.)),
            point(px(0.), px(10.)),
        ];
        assert!(in_triangle(point(px(2.), px(2.)), t));
        assert!(in_triangle(point(px(5.), px(0.)), t), "on an edge");
        assert!(!in_triangle(point(px(8.), px(8.)), t));
        assert!(!in_triangle(point(px(-1.), px(2.)), t));
    }

    #[test]
    fn moving_toward_the_submenu_across_other_rows_keeps_it() {
        let aim = Aim::new();
        aim.moved(point(px(200.), px(110.)));
        // Down and right, toward the submenu's left edge: crossing the next row.
        assert!(aim.heading_into(point(px(230.), px(130.)), submenu()));
    }

    #[test]
    fn moving_away_or_along_the_rows_lets_the_row_take_over() {
        let aim = Aim::new();
        aim.moved(point(px(200.), px(110.)));
        assert!(
            !aim.heading_into(point(px(180.), px(140.)), submenu()),
            "back left"
        );
        assert!(
            !aim.heading_into(point(px(200.), px(150.)), submenu()),
            "straight down"
        );
        assert!(
            !aim.heading_into(point(px(230.), px(300.)), submenu()),
            "below it"
        );
    }

    #[test]
    fn nothing_is_aimed_at_before_a_first_move_or_at_a_submenu_not_drawn() {
        let aim = Aim::new();
        assert!(!aim.heading_into(point(px(230.), px(130.)), submenu()));
        aim.moved(point(px(200.), px(110.)));
        assert!(!aim.heading_into(point(px(230.), px(130.)), Bounds::default()));
        aim.forget();
        assert!(!aim.heading_into(point(px(230.), px(130.)), submenu()));
    }

    #[test]
    fn a_submenu_flipped_to_the_left_is_aimed_at_by_its_right_edge() {
        let flipped = Bounds::new(point(px(0.), px(100.)), size(px(196.), px(160.)));
        let aim = Aim::new();
        aim.moved(point(px(250.), px(110.)));
        assert!(aim.heading_into(point(px(220.), px(130.)), flipped));
        assert!(!aim.heading_into(point(px(280.), px(130.)), flipped));
    }
}
