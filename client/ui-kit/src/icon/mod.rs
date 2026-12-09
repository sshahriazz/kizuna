//! The `Icon` enum (docs/04 §8.4): every icon a screen may ask for, by Kizuna's name, with the
//! Phosphor icon that draws it. The list is generated from the design tokens; which weight an
//! identity draws is on the theme (`Theme::icons`, read through [`Icon::weight`]). Drawing the icons (the bundled SVGs,
//! sizes, micro-animations) is K10.

use crate::tokens::IconWeight;

/// Declares `Icon` from the generated list: `Name = "kizuna-name", "phosphor-name", mark: bool,
/// active: bool;`.
macro_rules! icon_set {
    ($($(#[$doc:meta])* $variant:ident = $name:literal, $phosphor:literal, mark: $mark:literal, active: $active:literal;)+) => {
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
        }
    };
}

pub(crate) use icon_set;

pub use crate::tokens::Icon;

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
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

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
    }

    #[test]
    fn the_active_set_turns_to_the_active_weight() {
        let style = crate::tokens::Identity::Sumi.tokens().icons;
        for icon in Icon::ALL {
            let on = icon.weight(&style, true);
            if icon.has_active() {
                assert_eq!(on, style.active_weight, "{}", icon.name());
            } else {
                assert_eq!(on, icon.weight(&style, false), "{}", icon.name());
            }
        }
    }
}
