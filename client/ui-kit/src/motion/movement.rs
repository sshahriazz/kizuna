//! Movement apart from fades (docs/04 §7.2.4): the only things that move, how far, how GPUI
//! draws it, and what each becomes under reduce motion (§7.2.5). Messages, rows, typing dots,
//! counts, badges and presence never move: they fade or change colour.

use gpui::{Pixels, Point, point};

use super::SpringToken;
use crate::theme::Motion;
use crate::vendored::motion::PresenceSample;

/// Everything that moves (§7.2.4's rows; icons are §8.6, [`super::icon`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mover {
    /// Menus, popovers and the emoji picker: away from their anchor.
    Overlay,
    QuickSwitcher,
    Dialog,
    Toast,
    /// The "N new messages" pill.
    Pill,
    /// A pane over the main pane, a sheet, the compact sidebar: in from its window edge.
    PaneOver,
    /// A pane beside the main pane, the sidebar: its surface widens in its slot.
    PaneBeside,
    ConnectionBanner,
    /// The toasts behind one that leaves close the gap.
    ToastGap,
    /// The emoji you add grows in its fixed box.
    ReactionEmoji,
    /// The burst's ring expands.
    ReactionBurst,
    SwitchKnob,
    /// A tab's or category's underline, to the new tab.
    Underline,
    ReorderGap,
    CheckMark,
    /// Follows the pointer with no animation.
    DragPreview,
}

/// How GPUI draws the movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// `top`, `left` or `bottom` on the box.
    Offset,
    /// The box's width or height.
    Size,
    /// An SVG's scale.
    SvgScale,
    /// The emoji's drawn size in a fixed box.
    DrawnSize,
    /// GPUI's drag preview, no animation.
    Pointer,
}

/// How far it travels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// A fixed distance (each at most `max_move`).
    Distance(Pixels),
    /// At most this far (the banner's height).
    AtMost(Pixels),
    /// Its own width, height or slot (panes, the gap, the track, between tabs).
    OwnSize,
    /// From this scale to full size.
    GrowFrom(f32),
    /// The burst's ring, the emoji's growth: the identity's burst values.
    Burst,
    /// Wherever the pointer goes.
    Pointer,
}

/// What drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// A timed entrance or exit (`Presence`, `with_animation`).
    Timed,
    Spring(SpringToken),
    None,
}

/// What it becomes under reduce motion (§7.2.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnderReduce {
    /// Entering or leaving: the reduced fade, at the end position and size.
    ReducedFade,
    /// Something that stays: at its new place at once.
    Instant,
    /// Not shown at all (the burst).
    NotShown,
}

impl Mover {
    pub const ALL: [Self; 16] = [
        Self::Overlay,
        Self::QuickSwitcher,
        Self::Dialog,
        Self::Toast,
        Self::Pill,
        Self::PaneOver,
        Self::PaneBeside,
        Self::ConnectionBanner,
        Self::ToastGap,
        Self::ReactionEmoji,
        Self::ReactionBurst,
        Self::SwitchKnob,
        Self::Underline,
        Self::ReorderGap,
        Self::CheckMark,
        Self::DragPreview,
    ];

    #[must_use]
    pub const fn how(self) -> How {
        match self {
            Self::Overlay
            | Self::QuickSwitcher
            | Self::Dialog
            | Self::Toast
            | Self::Pill
            | Self::PaneOver
            | Self::ToastGap
            | Self::SwitchKnob => How::Offset,
            // The underline moves (offset) and fits its width (size); the gap is a size.
            Self::PaneBeside | Self::ConnectionBanner | Self::ReorderGap | Self::Underline => {
                How::Size
            }
            Self::ReactionBurst | Self::CheckMark => How::SvgScale,
            Self::ReactionEmoji => How::DrawnSize,
            Self::DragPreview => How::Pointer,
        }
    }

    #[must_use]
    pub fn reach(self, motion: &Motion) -> Reach {
        let movement = &motion.movement;
        match self {
            Self::Overlay => Reach::Distance(movement.menu_popover_picker),
            Self::QuickSwitcher => Reach::Distance(movement.quick_switcher),
            Self::Dialog => Reach::Distance(movement.dialog),
            Self::Toast => Reach::Distance(motion.moves.toast),
            Self::Pill => Reach::Distance(motion.moves.pill),
            Self::ConnectionBanner => Reach::AtMost(movement.connection_banner_max),
            Self::PaneOver
            | Self::PaneBeside
            | Self::ToastGap
            | Self::SwitchKnob
            | Self::Underline
            | Self::ReorderGap => Reach::OwnSize,
            Self::ReactionEmoji | Self::ReactionBurst => Reach::Burst,
            Self::CheckMark => Reach::GrowFrom(motion.icon.grow_from),
            Self::DragPreview => Reach::Pointer,
        }
    }

    #[must_use]
    pub const fn driver(self) -> Driver {
        match self {
            Self::Overlay
            | Self::QuickSwitcher
            | Self::Dialog
            | Self::Toast
            | Self::Pill
            | Self::ReactionBurst
            | Self::CheckMark => Driver::Timed,
            // The banner grows with `spring-settle` (§7.3 row 14).
            Self::PaneOver | Self::PaneBeside | Self::ToastGap | Self::ConnectionBanner => {
                Driver::Spring(SpringToken::Settle)
            }
            Self::SwitchKnob | Self::Underline | Self::ReorderGap => {
                Driver::Spring(SpringToken::Snug)
            }
            Self::ReactionEmoji => Driver::Spring(SpringToken::Lift),
            Self::DragPreview => Driver::None,
        }
    }

    /// Whether it moves because it enters or leaves (an overlay, a pane), rather than
    /// moving while it stays (a knob, an underline).
    #[must_use]
    pub const fn enters(self) -> bool {
        matches!(
            self,
            Self::Overlay
                | Self::QuickSwitcher
                | Self::Dialog
                | Self::Toast
                | Self::Pill
                | Self::PaneOver
                | Self::PaneBeside
                | Self::ConnectionBanner
        )
    }

    /// Its reduce-motion rule (§7.2.5).
    #[must_use]
    pub const fn under_reduce(self) -> UnderReduce {
        match self {
            // Only the burst is not shown; the emoji's pop (`spring-lift`) is simply at its
            // size at once (§7.3 rows 52, 54).
            Self::ReactionBurst => UnderReduce::NotShown,
            // A check appears at once (§8.6); a drag preview never animated.
            Self::ReactionEmoji | Self::CheckMark | Self::DragPreview => UnderReduce::Instant,
            _ if self.enters() => UnderReduce::ReducedFade,
            _ => UnderReduce::Instant,
        }
    }
}

/// Which way an entering element moves (it starts that far the other way).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    Up,
    Down,
    Left,
    Right,
}

/// An entrance's movement: `distance` toward a side, run by a [`PresenceSample`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Travel {
    pub toward: Toward,
    pub distance: Pixels,
}

impl Travel {
    /// The offset to draw at `sample`: the distance still to go while entering, against its
    /// direction; zero once present, while exiting (exits fade where they are) and under
    /// reduce motion.
    #[must_use]
    pub fn offset(&self, sample: &PresenceSample) -> Point<Pixels> {
        let left = sample.entering_offset(self.distance);
        let none = Pixels::ZERO;
        match self.toward {
            Toward::Up => point(none, left),
            Toward::Down => point(none, -left),
            Toward::Left => point(left, none),
            Toward::Right => point(-left, none),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn fixed_distances_stay_within_the_movement_cap() {
        for identity in Identity::ALL {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
            let m = &theme.motion;
            for mover in Mover::ALL {
                match mover.reach(m) {
                    Reach::Distance(d) | Reach::AtMost(d) if mover != Mover::ConnectionBanner => {
                        assert!(d > Pixels::ZERO && d <= m.rules.max_move, "{mover:?} {d:?}");
                    }
                    Reach::GrowFrom(scale) => assert!(scale > 0.0 && scale < 1.0),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn each_movement_has_its_reduce_motion_rule() {
        use UnderReduce::*;
        let expect = [
            (Mover::Dialog, ReducedFade),
            (Mover::Toast, ReducedFade),
            (Mover::PaneOver, ReducedFade),
            (Mover::ConnectionBanner, ReducedFade),
            (Mover::SwitchKnob, Instant),
            (Mover::Underline, Instant),
            (Mover::ReorderGap, Instant),
            (Mover::ToastGap, Instant),
            (Mover::ReactionEmoji, Instant),
            (Mover::ReactionBurst, NotShown),
            (Mover::CheckMark, Instant),
        ];
        for (mover, rule) in expect {
            assert_eq!(mover.under_reduce(), rule, "{mover:?}");
        }
        for mover in Mover::ALL {
            if mover.enters() {
                assert_eq!(mover.under_reduce(), ReducedFade, "{mover:?}");
            }
        }
    }
}
