//! Icons (docs/04 §8): one library, Phosphor 2.1.1 (MIT), behind the [`Icon`] enum. The list is
//! generated from the design tokens; the identity chooses only the weight, which the theme
//! carries (`Theme::icons`, read through [`Icon::weight`]), so icon code never names an
//! identity.
//!
//! - **Files** ([`Assets`]): `assets/icons/<weight>/<name>.svg`, upstream bytes copied by
//!   `docs/design/kit_icons.py`, embedded with `include_bytes!` and served to GPUI as
//!   `icons/<weight>/<name>.svg`. Views draw `svg().path(..)` with a `&'static str`, never
//!   `svg().data(..)` (which hashes and copies its bytes on every render in gpui-pre 0.3.16).
//!   Phosphor's licence is [`LICENCE`].
//! - **Drawing** ([`icon`]): a still icon at a size token ([`IconSize`], through
//!   [`Sizable`](crate::traits::Sizable)) in a colour token ([`IconColor`]); decorative unless it
//!   is given a name. The two loops (`loader`, `search`, only while waiting) are SVG timed
//!   transformations, so the view holding them never re-renders for them.
//! - **Moments** ([`IconMoment`], §8.6): a one-shot moves in its own small leaf view, from a
//!   caller-owned [`MomentPlayer`](crate::motion::MomentPlayer), so a row that scrolls out and
//!   back never replays it; only it and the thin views above it re-render while it moves.

mod assets;
mod element;
mod moment;
mod preview;
mod style;

pub use assets::{Assets, LICENCE, SHIPPED};
pub(crate) use element::glyph;
pub use element::{IconElement, icon};
pub use moment::IconMoment;
pub use style::{IconColor, IconSize};

pub use crate::tokens::{Icon, IconWeight};

/// Declares `Icon` from the generated list: `Name = "kizuna-name", "phosphor-name", mark: bool,
/// active: bool;`. Each icon's files are embedded here, so an icon without its file in a weight
/// the kit ships doesn't build.
macro_rules! icon_set {
    ($($(#[$doc:meta])* $variant:ident = $name:literal, $phosphor:literal, mark: $mark:literal, active: $active:tt;)+) => {
        /// An icon, by Kizuna's name.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($(#[$doc])* $variant,)+
        }

        impl Icon {
            /// Every icon, in the design's order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Kizuna's name (`docs/04` §8.4).
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }

            /// The icon called `name` (Kizuna's name).
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }

            /// The Phosphor icon that draws it.
            #[must_use]
            pub const fn phosphor(self) -> &'static str {
                match self {
                    $(Self::$variant => $phosphor,)+
                }
            }

            /// A mark (check, x, plus, minus, dots): drawn in the identity's mark weight.
            #[must_use]
            pub const fn is_mark(self) -> bool {
                match self {
                    $(Self::$variant => $mark,)+
                }
            }

            /// In the active set (a pinned pin, a saved bookmark): drawn in the active weight
            /// while on.
            #[must_use]
            pub const fn has_active(self) -> bool {
                match self {
                    $(Self::$variant => $active,)+
                }
            }

            /// Its file in `weight`, as GPUI asks for it (`icons/regular/bell.svg`); `None`
            /// where the kit doesn't ship it in that weight.
            #[must_use]
            pub const fn file(self, weight: crate::tokens::IconWeight) -> Option<&'static str> {
                match self {
                    $(Self::$variant => crate::icon::icon_file!(path, $active, $name, weight),)+
                }
            }

            /// The SVG in `weight`, embedded; `None` where [`Self::file`] is.
            #[must_use]
            pub const fn bytes(self, weight: crate::tokens::IconWeight) -> Option<&'static [u8]> {
                match self {
                    $(Self::$variant => crate::icon::icon_file!(bytes, $active, $name, weight),)+
                }
            }
        }
    };
}

/// One icon's file in a weight: its served path (`path`) or its embedded bytes (`bytes`).
/// Light, regular and duotone hold every icon; fill only the active set; thin and bold aren't
/// shipped ([`SHIPPED`]).
macro_rules! icon_file {
    ($kind:ident, $active:tt, $name:literal, $weight:expr) => {
        match $weight {
            crate::tokens::IconWeight::Light => Some(crate::icon::icon_file!(@$kind light $name)),
            crate::tokens::IconWeight::Regular => {
                Some(crate::icon::icon_file!(@$kind regular $name))
            }
            crate::tokens::IconWeight::Duotone => {
                Some(crate::icon::icon_file!(@$kind duotone $name))
            }
            crate::tokens::IconWeight::Fill => crate::icon::icon_file!(@fill $kind $active $name),
            crate::tokens::IconWeight::Thin | crate::tokens::IconWeight::Bold => None,
        }
    };
    (@path $weight:ident $name:literal) => {
        concat!("icons/", stringify!($weight), "/", $name, ".svg")
    };
    (@bytes $weight:ident $name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/",
            stringify!($weight),
            "/",
            $name,
            ".svg"
        )) as &'static [u8]
    };
    (@fill $kind:ident true $name:literal) => {
        Some(crate::icon::icon_file!(@$kind fill $name))
    };
    (@fill $kind:ident false $name:literal) => {
        None
    };
}

pub(crate) use {icon_file, icon_set};

impl Icon {
    /// The weight this icon is drawn in, given an identity's icon style; `active` only matters
    /// for the active set.
    #[must_use]
    pub const fn weight(self, style: &crate::tokens::IconStyle, active: bool) -> IconWeight {
        if active && self.has_active() {
            style.active_weight
        } else if self.is_mark() {
            style.mark_weight
        } else {
            style.weight
        }
    }

    /// The file it is drawn from in `style`: its weight's, or regular's where the kit doesn't
    /// ship that weight (regular always ships: the fallback, docs/04 §8.5).
    #[must_use]
    pub const fn path(self, style: &crate::tokens::IconStyle, active: bool) -> &'static str {
        match self.file(self.weight(style, active)) {
            Some(path) => path,
            None => match self.file(IconWeight::Regular) {
                Some(path) => path,
                None => "",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::tokens::Identity;

    #[test]
    fn names_are_unique_and_the_marks_are_the_five() {
        let names: HashSet<&str> = Icon::ALL.iter().map(|icon| icon.name()).collect();
        assert_eq!(names.len(), Icon::ALL.len());
        let mut marks: Vec<&str> = Icon::ALL
            .iter()
            .filter(|icon| icon.is_mark())
            .map(|icon| icon.name())
            .collect();
        marks.sort_unstable();
        assert_eq!(marks, ["check", "dots", "minus", "plus", "x"]);
        for icon in Icon::ALL {
            assert_eq!(Icon::from_name(icon.name()), Some(*icon));
        }
        assert_eq!(Icon::from_name("star"), None, "listed, not bundled");
    }

    #[test]
    fn the_active_set_turns_to_the_active_weight() {
        let style = Identity::Sumi.tokens().icons;
        for icon in Icon::ALL {
            let on = icon.weight(&style, true);
            if icon.has_active() {
                assert_eq!(on, style.active_weight, "{}", icon.name());
            } else {
                assert_eq!(on, icon.weight(&style, false), "{}", icon.name());
            }
        }
    }

    #[test]
    fn every_icon_has_a_file_in_each_weight_an_identity_draws() {
        for identity in Identity::ALL {
            let style = identity.tokens().icons;
            for icon in Icon::ALL {
                for active in [false, true] {
                    let weight = icon.weight(&style, active);
                    let path = icon.file(weight);
                    assert!(
                        path.is_some(),
                        "{identity:?}: {} in {weight:?}",
                        icon.name()
                    );
                    assert_eq!(icon.path(&style, active), path.unwrap_or_default());
                    assert!(icon.bytes(weight).is_some_and(|b| !b.is_empty()));
                }
            }
        }
    }

    #[test]
    fn paths_name_the_weight_and_the_icon_and_fill_holds_only_the_active_set() {
        assert_eq!(
            Icon::Bell.file(IconWeight::Regular),
            Some("icons/regular/bell.svg")
        );
        assert_eq!(
            Icon::AddReaction.file(IconWeight::Duotone),
            Some("icons/duotone/add-reaction.svg")
        );
        assert_eq!(Icon::Pin.file(IconWeight::Fill), Some("icons/fill/pin.svg"));
        assert_eq!(Icon::Bell.file(IconWeight::Fill), None);
        assert_eq!(Icon::Bell.file(IconWeight::Thin), None);
        assert_eq!(Icon::Bell.bytes(IconWeight::Bold), None);
    }
}
