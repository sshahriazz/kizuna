//! Where the panes go (docs/04 §5 "Who gives up width", §5.1): the person's [`PaneSizes`] and
//! the window's width and class give an [`Arrangement`].
//!
//! - **Wide:** the sidebar and the right panel push the main pane. When all three don't fit,
//!   the right panel, then the sidebar, give up width down to their minimum; past that the
//!   right panel overlays the main pane instead.
//! - **Medium:** the sidebar pushes (giving up width down to its minimum); the right panel
//!   overlays.
//! - **Compact:** the sidebar is hidden behind the rail and opens over the main pane; the
//!   right panel opens over everything as a full-height sheet (§5.1), rising from the bottom.
//!
//! The saved sizes never change by themselves: widen the window and the panes come back.

use gpui::Pixels;

use crate::Theme;
use crate::responsive::SizeClass;
use crate::tokens::Layout;

/// What the person chose; the app saves it between runs (docs/04 §5 "Saved").
///
/// A width left `None` is the density's default (`layout-sidebar`, `layout-panel`): a saved
/// width wins over the density's, and changing density never moves a pane the person sized.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PaneSizes {
    pub sidebar: Option<Pixels>,
    pub right: Option<Pixels>,
    pub sidebar_collapsed: bool,
    pub right_open: bool,
}

/// `value` within `[min, max]`; a value that is missing or not a number is `default`.
fn clamp_or(value: Option<Pixels>, min: Pixels, max: Pixels, default: Pixels) -> Pixels {
    value
        .filter(|v| v.as_f32().is_finite())
        .map_or(default, |v| v.clamp(min, max))
}

impl PaneSizes {
    /// The sidebar's width, within `layout-sidebar`'s range.
    #[must_use]
    pub fn sidebar_width(&self, layout: &Layout) -> Pixels {
        clamp_or(
            self.sidebar,
            layout.sidebar_min,
            layout.sidebar_max,
            layout.sidebar,
        )
    }

    /// The right panel's width, within `layout-panel`'s range.
    #[must_use]
    pub fn right_width(&self, layout: &Layout) -> Pixels {
        clamp_or(self.right, layout.panel_min, layout.panel_max, layout.panel)
    }

    /// Widths inside their ranges (a saved file may be from another build, or edited by
    /// hand); a width that is not a number goes back to the default.
    #[must_use]
    pub fn sanitized(self, layout: &Layout) -> Self {
        let finite = |w: Option<Pixels>| w.filter(|v| v.as_f32().is_finite());
        Self {
            sidebar: finite(self.sidebar).map(|_| self.sidebar_width(layout)),
            right: finite(self.right).map(|_| self.right_width(layout)),
            ..self
        }
    }
}

/// Where a pane is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    /// Beside the main pane, this wide.
    Docked(Pixels),
    /// Over the main pane, this wide, in from its window edge.
    Overlay(Pixels),
    /// Over the whole window, this wide and its full height, up from the bottom: a compact
    /// window's right panel (§5.1 "full-height sheets", §7.3 row 5).
    Sheet(Pixels),
    Hidden,
}

impl Placement {
    #[must_use]
    pub fn is_shown(self) -> bool {
        self != Self::Hidden
    }

    /// Whether it is drawn over the main pane (Esc closes it, a scrim is behind it).
    #[must_use]
    pub const fn is_over(self) -> bool {
        matches!(self, Self::Overlay(_) | Self::Sheet(_))
    }

    /// Whether `self` and `other` are the same kind of place, whatever their widths: a pane
    /// that changes kind (a window resized across a breakpoint) changes at once (§7.3 row 16).
    #[must_use]
    pub fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// Its width where it shows.
    #[must_use]
    pub fn width(self) -> Pixels {
        match self {
            Self::Docked(w) | Self::Overlay(w) | Self::Sheet(w) => w,
            Self::Hidden => Pixels::ZERO,
        }
    }

    /// The width it takes from the main pane.
    #[must_use]
    pub fn docked_width(self) -> Pixels {
        match self {
            Self::Docked(w) => w,
            _ => Pixels::ZERO,
        }
    }
}

/// What shows, for one window width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrangement {
    pub sidebar: Placement,
    pub right: Placement,
    /// Whether the sidebar's splitter shows: also while the sidebar is collapsed, beside the
    /// rail, so it can be dragged or Entered back out.
    pub sidebar_splitter: bool,
}

/// What shows in a window `width` wide of class `class`, with the theme's layout tokens and
/// splitter line. `sidebar_peek`: a compact window's sidebar has been opened over the main
/// pane.
#[must_use]
pub fn arrange(
    sizes: PaneSizes,
    width: Pixels,
    class: SizeClass,
    sidebar_peek: bool,
    theme: &Theme,
) -> Arrangement {
    let layout = &theme.layout;
    let sidebar_w = sizes.sidebar_width(layout);
    let right_w = sizes.right_width(layout);
    let beside_rail = (width - layout.rail).max(Pixels::ZERO);
    match class {
        SizeClass::Compact => Arrangement {
            sidebar: if sidebar_peek {
                Placement::Overlay(sidebar_w.min(beside_rail))
            } else {
                Placement::Hidden
            },
            right: if sizes.right_open {
                Placement::Sheet(width)
            } else {
                Placement::Hidden
            },
            sidebar_splitter: false,
        },
        SizeClass::Medium | SizeClass::Wide => {
            beside(sizes, class, beside_rail, sidebar_w, right_w, theme)
        }
    }
}

/// Medium and wide windows: the sidebar beside the main pane, the right panel beside it too
/// when it fits (wide only), over it when not.
fn beside(
    sizes: PaneSizes,
    class: SizeClass,
    beside_rail: Pixels,
    sidebar_w: Pixels,
    right_w: Pixels,
    theme: &Theme,
) -> Arrangement {
    let layout = &theme.layout;
    let line = theme.line.divider;
    let zero = Pixels::ZERO;
    let collapsed = sizes.sidebar_collapsed;
    let wanted = if collapsed { zero } else { sidebar_w };
    // The sidebar gives up width (to its minimum) when the main pane would be narrower than
    // `layout-main-min`.
    let shrink = |sidebar: Pixels, spare: Pixels| -> (Pixels, Pixels) {
        if spare >= zero || collapsed {
            return (sidebar, spare);
        }
        let give = (sidebar - layout.sidebar_min).max(zero).min(-spare);
        (sidebar - give, spare + give)
    };
    // Wide: the right panel docks if, giving up width itself first and then the sidebar's,
    // the main pane keeps its minimum. Each docked pane's splitter line takes its width.
    let docked = (sizes.right_open && class == SizeClass::Wide)
        .then(|| {
            let spare = beside_rail - line * 2.0 - wanted - right_w - layout.main_min;
            let give = if spare < zero {
                (right_w - layout.panel_min).min(-spare)
            } else {
                zero
            };
            let (sidebar, spare) = shrink(wanted, spare + give);
            (spare >= zero).then_some((sidebar, right_w - give))
        })
        .flatten();
    let (sidebar, right) = match docked {
        Some((sidebar, right)) => (sidebar, Placement::Docked(right)),
        None => {
            let spare = beside_rail - line - wanted - layout.main_min;
            let right = if sizes.right_open {
                Placement::Overlay(right_w.min(beside_rail))
            } else {
                Placement::Hidden
            };
            (shrink(wanted, spare).0, right)
        }
    };
    Arrangement {
        sidebar: if collapsed {
            Placement::Hidden
        } else {
            Placement::Docked(sidebar)
        },
        right,
        sidebar_splitter: true,
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    fn sizes(sidebar: f32, right: f32, open: bool) -> PaneSizes {
        PaneSizes {
            sidebar: Some(px(sidebar)),
            right: Some(px(right)),
            sidebar_collapsed: false,
            right_open: open,
        }
    }

    /// Every identity at both densities: the rail, the line and the defaults differ.
    fn each_theme(check: impl Fn(&Theme)) {
        for identity in Identity::ALL {
            for density in Density::ALL {
                check(&Theme::new(identity, Variant::Light, density, 1.0));
            }
        }
    }

    fn close(a: Pixels, b: Pixels) -> bool {
        (a.as_f32() - b.as_f32()).abs() < 0.01
    }

    #[test]
    fn wide_windows_push_the_main_pane_and_keep_it_readable() {
        each_theme(|t| {
            let l = &t.layout;
            let line = t.line.divider;
            let s = sizes(264.0, 360.0, true);
            // Exactly room for everything as chosen, then `d` px less.
            let room = |d: f32| l.rail + line * 2.0 + px(264.0) + px(360.0) + l.main_min - px(d);
            let main = |a: &Arrangement, w: Pixels| {
                w - l.rail - line * 2.0 - a.sidebar.docked_width() - a.right.docked_width()
            };
            let wide = |w: Pixels| arrange(s, w, SizeClass::Wide, false, t);
            let a = wide(room(-100.0));
            assert_eq!(a.sidebar, Placement::Docked(px(264.0)));
            assert_eq!(a.right, Placement::Docked(px(360.0)));
            // Tighter: the right panel gives up width first…
            let a = wide(room(30.0));
            assert_eq!(a.sidebar, Placement::Docked(px(264.0)));
            assert_eq!(a.right, Placement::Docked(px(330.0)));
            assert!(close(main(&a, room(30.0)), l.main_min));
            // …then the sidebar, down to its minimum…
            let a = wide(room(60.0));
            assert_eq!(a.right, Placement::Docked(l.panel_min));
            assert_eq!(a.sidebar, Placement::Docked(px(264.0 - 20.0)));
            assert!(close(main(&a, room(60.0)), l.main_min));
            // …and past that the panel overlays instead, sizes untouched.
            let a = wide(room(100.0));
            assert_eq!(a.sidebar, Placement::Docked(px(264.0)));
            assert_eq!(a.right, Placement::Overlay(px(360.0)));
            // The widest sidebar in the narrowest wide window still leaves the main pane its
            // minimum when it can.
            let w = l.breakpoint_wide;
            let a = arrange(sizes(360.0, 360.0, false), w, SizeClass::Wide, false, t);
            let left = (w - l.rail - line - l.main_min).clamp(l.sidebar_min, l.sidebar_max);
            assert_eq!(a.sidebar, Placement::Docked(left));
            // Closed: hidden.
            let a = arrange(
                sizes(300.0, 400.0, false),
                room(-500.0),
                SizeClass::Wide,
                false,
                t,
            );
            assert_eq!(a.right, Placement::Hidden);
            assert_eq!(a.sidebar, Placement::Docked(px(300.0)));
        });
    }

    #[test]
    fn medium_windows_overlay_the_panel_and_compact_ones_hide_the_sidebar() {
        each_theme(|t| {
            let l = &t.layout;
            let line = t.line.divider;
            let s = sizes(264.0, 360.0, true);
            let roomy = l.rail + line + px(264.0) + l.main_min + px(10.0);
            let a = arrange(s, roomy, SizeClass::Medium, false, t);
            assert_eq!(a.sidebar, Placement::Docked(px(264.0)));
            assert_eq!(a.right, Placement::Overlay(px(360.0)));
            // Narrower: the sidebar gives up width for the main pane, down to its minimum
            // (then the main pane takes what is left).
            let tight = roomy - px(30.0);
            let a = arrange(s, tight, SizeClass::Medium, false, t);
            assert_eq!(a.sidebar, Placement::Docked(px(264.0 - 20.0)));
            let a = arrange(s, l.breakpoint_medium, SizeClass::Medium, false, t);
            let left = (l.breakpoint_medium - l.rail - line - l.main_min).max(l.sidebar_min);
            assert_eq!(a.sidebar, Placement::Docked(left.min(px(264.0))));
            assert!(a.sidebar_splitter);

            let a = arrange(s, px(500.0), SizeClass::Compact, false, t);
            assert_eq!(a.sidebar, Placement::Hidden);
            assert_eq!(
                a.right,
                Placement::Sheet(px(500.0)),
                "a full-height sheet, full width"
            );
            assert!(a.right.is_over() && Placement::Overlay(px(1.0)).is_over());
            assert!(a.right.same_kind(Placement::Sheet(px(1.0))));
            assert!(!a.right.same_kind(Placement::Overlay(px(500.0))));
            assert!(!a.sidebar_splitter);
            let narrow = l.rail + px(200.0);
            let a = arrange(
                sizes(264.0, 360.0, false),
                narrow,
                SizeClass::Compact,
                true,
                t,
            );
            assert_eq!(
                a.sidebar,
                Placement::Overlay(px(200.0)),
                "fits beside the rail"
            );
        });
    }

    #[test]
    fn a_collapsed_sidebar_keeps_its_splitter_and_its_width() {
        each_theme(|t| {
            let s = PaneSizes {
                sidebar_collapsed: true,
                ..sizes(300.0, 360.0, false)
            };
            let a = arrange(s, px(1200.0), SizeClass::Wide, false, t);
            assert_eq!(a.sidebar, Placement::Hidden);
            assert!(a.sidebar_splitter);
            assert_eq!(
                s.sanitized(&t.layout).sidebar,
                Some(px(300.0)),
                "remembered for later"
            );
        });
    }

    #[test]
    fn saved_sizes_are_kept_in_range_and_defaults_follow_the_density() {
        each_theme(|t| {
            let l = &t.layout;
            let s = PaneSizes {
                sidebar: Some(px(9_000.0)),
                right: Some(px(f32::NAN)),
                ..PaneSizes::default()
            }
            .sanitized(l);
            assert_eq!(s.sidebar, Some(l.sidebar_max));
            assert_eq!(s.right, None, "not a number: the default");
            assert_eq!(s.right_width(l), l.panel);
            let partial = PaneSizes {
                sidebar: Some(px(100.0)),
                ..PaneSizes::default()
            };
            assert_eq!(partial.sanitized(l).sidebar, Some(l.sidebar_min));
            assert_eq!(PaneSizes::default().sidebar_width(l), l.sidebar);
        });
    }
}
