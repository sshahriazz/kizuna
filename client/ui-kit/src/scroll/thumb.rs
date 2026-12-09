//! The thumb's maths (ported from v1, where it was proven): how long the thumb is and where it
//! sits for a pane's scroll state, and the inverse, the scroll a dragged thumb asks for. Plain
//! numbers in px, so it is tested without a window.

/// Less overflow than this is no overflow (rounding in layout), in px.
const NO_OVERFLOW: f32 = 0.5;

/// One scroll pane, in px: how tall its viewport is, how much further it can scroll, and the
/// shortest thumb (`space-8`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    pub viewport: f32,
    pub max: f32,
    pub min_thumb: f32,
}

/// Where the thumb is drawn, from the track's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    pub top: f32,
    pub height: f32,
}

impl Thumb {
    /// Whether `y` (from the track's top) falls on the thumb.
    #[must_use]
    pub fn contains(&self, y: f32) -> bool {
        (self.top..self.top + self.height).contains(&y)
    }
}

impl Track {
    /// The thumb for a pane scrolled `scrolled` (≥ 0) down: as long as the share of the content
    /// that shows (at least `min_thumb`), as far down as the pane is scrolled. `None` when
    /// nothing overflows, so no bar shows.
    #[must_use]
    pub fn thumb(&self, scrolled: f32) -> Option<Thumb> {
        if self.max <= NO_OVERFLOW || self.viewport <= 0.0 {
            return None;
        }
        let viewport = self.viewport;
        let height = (viewport * viewport / (viewport + self.max))
            .max(self.min_thumb)
            .min(viewport);
        let travel = viewport - height;
        let top = (scrolled.clamp(0.0, self.max) / self.max) * travel;
        Some(Thumb { top, height })
    }

    /// The scroll that puts the thumb's top at `top` (the inverse of [`Self::thumb`]), clamped
    /// to the track.
    #[must_use]
    pub fn scrolled_for(&self, top: f32) -> f32 {
        let Some(thumb) = self.thumb(0.0) else {
            return 0.0;
        };
        let travel = self.viewport - thumb.height;
        if travel <= 0.0 {
            return 0.0;
        }
        (top.clamp(0.0, travel) / travel) * self.max
    }

    /// The thumb's top after a press at `y` on the track away from the thumb: centred on the
    /// press, clamped to the track.
    #[must_use]
    pub fn jumped_top(&self, y: f32) -> f32 {
        let Some(thumb) = self.thumb(0.0) else {
            return 0.0;
        };
        (y - thumb.height / 2.0).clamp(0.0, self.viewport - thumb.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: f32 = 32.0;

    fn track(viewport: f32, max: f32) -> Track {
        Track {
            viewport,
            max,
            min_thumb: MIN,
        }
    }

    #[test]
    fn the_thumb_shows_how_much_is_visible_and_where() {
        assert_eq!(track(400.0, 0.0).thumb(0.0), None, "nothing to scroll");
        let half = track(400.0, 400.0);
        // Half the content visible: a half-height thumb.
        let at = |scrolled| half.thumb(scrolled).map(|t| (t.top, t.height));
        assert_eq!(at(0.0), Some((0.0, 200.0)));
        assert_eq!(at(400.0), Some((200.0, 200.0)));
        assert_eq!(at(200.0), Some((100.0, 200.0)));
        // Very long content: the thumb keeps a usable size.
        let long = track(400.0, 100_000.0).thumb(0.0).expect("overflows");
        assert!((long.height - MIN).abs() < f32::EPSILON);
        // Dragging the thumb back maps to the same scroll.
        assert!((half.scrolled_for(100.0) - 200.0).abs() < 1e-3);
        assert!((half.scrolled_for(900.0) - 400.0).abs() < 1e-3, "clamped");
    }

    #[test]
    fn a_press_on_the_track_centres_the_thumb_there() {
        let half = track(400.0, 400.0);
        assert!(
            (half.jumped_top(300.0) - 200.0).abs() < 1e-3,
            "clamped at the end"
        );
        assert!((half.jumped_top(150.0) - 50.0).abs() < 1e-3);
        assert!(half.jumped_top(10.0).abs() < 1e-3, "clamped at the start");
        let thumb = half.thumb(0.0).expect("overflows");
        assert!(thumb.contains(10.0) && !thumb.contains(250.0));
    }
}
