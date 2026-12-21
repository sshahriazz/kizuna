//! An avatar's size tokens (docs/04 §4 Sizes, §9.7 "Avatar") and what each size decides: one
//! initial or two, the outline, and the presence mark's size and ring.

use gpui::Pixels;

use crate::Theme;
use crate::tokens::PresenceSize;

/// An avatar size token. `Row` and `Message` are density tokens (**D**).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AvatarSize {
    /// `size-avatar-16`.
    S16,
    /// `size-avatar-20`: stacks in headers and thread summaries, chosen-people chips, the
    /// mention picker, search results.
    S20,
    /// `size-avatar-24`.
    S24,
    /// `size-avatar-28`.
    S28,
    /// `size-avatar-32`: the account strip, tall rows.
    #[default]
    S32,
    /// `size-avatar-38`.
    S38,
    /// `size-avatar-44`.
    S44,
    /// `size-avatar-64`: the profile popover.
    S64,
    /// `size-avatar-96`: the full profile, profile settings.
    S96,
    /// `size-avatar-row` (**D**): sidebar DM rows, line rows, table cells.
    Row,
    /// `size-avatar-message` (**D**): messages.
    Message,
}

impl AvatarSize {
    pub const ALL: [Self; 11] = [
        Self::S16,
        Self::S20,
        Self::S24,
        Self::S28,
        Self::S32,
        Self::S38,
        Self::S44,
        Self::S64,
        Self::S96,
        Self::Row,
        Self::Message,
    ];

    /// Its side in `theme`.
    #[must_use]
    pub const fn of(self, theme: &Theme) -> Pixels {
        let s = &theme.size;
        match self {
            Self::S16 => s.avatar_16,
            Self::S20 => s.avatar_20,
            Self::S24 => s.avatar_24,
            Self::S28 => s.avatar_28,
            Self::S32 => s.avatar_32,
            Self::S38 => s.avatar_38,
            Self::S44 => s.avatar_44,
            Self::S64 => s.avatar_64,
            Self::S96 => s.avatar_96,
            Self::Row => s.avatar_row,
            Self::Message => s.avatar_message,
        }
    }

    /// The token's name (`size-avatar-32`).
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::S16 => "size-avatar-16",
            Self::S20 => "size-avatar-20",
            Self::S24 => "size-avatar-24",
            Self::S28 => "size-avatar-28",
            Self::S32 => "size-avatar-32",
            Self::S38 => "size-avatar-38",
            Self::S44 => "size-avatar-44",
            Self::S64 => "size-avatar-64",
            Self::S96 => "size-avatar-96",
            Self::Row => "size-avatar-row",
            Self::Message => "size-avatar-message",
        }
    }

    /// Two initials from `size-avatar-28` up; one below.
    #[must_use]
    pub fn two_initials(self, theme: &Theme) -> bool {
        self.of(theme) >= theme.size.avatar_28
    }

    /// The `line-avatar` outline's width at this size: from `size-avatar-24` up, where the
    /// identity has one (`None` below, in a stack, or in an identity without one).
    #[must_use]
    pub fn outline(self, theme: &Theme) -> Option<Pixels> {
        let line = theme.line.avatar;
        (line > Pixels::ZERO && self.of(theme) >= theme.size.avatar_24).then_some(line)
    }

    /// The presence mark for this size (§4's table): its side and its ring.
    #[must_use]
    pub fn presence(self, theme: &Theme) -> PresenceSize {
        presence_for(self.of(theme), theme)
    }
}

/// How far a presence mark hangs past its avatar's right and bottom edges: a quarter of the
/// mark, rounded (the identity pages' 3 px for a 12-px mark on a 24-px face, 2 px for Sumi's
/// 9-px one). The mark sits out on the corner, so it never covers the face's initials (with a
/// flush mark, a row avatar's single initial was half under it).
#[must_use]
pub fn presence_hang(mark: PresenceSize) -> Pixels {
    (mark.badge / 4.).round()
}

/// The presence mark for an avatar `side` across: the first row of §4's table that covers it,
/// or the largest.
#[must_use]
pub fn presence_for(side: Pixels, theme: &Theme) -> PresenceSize {
    let table = &theme.size.presence;
    table
        .iter()
        .find(|p| side <= p.up_to)
        .or_else(|| table.last())
        .copied()
        .unwrap_or(PresenceSize {
            up_to: side,
            badge: theme.size.dot,
            ring: theme.line.stack,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn each_size_picks_its_initials_outline_and_mark() {
        for identity in Identity::ALL {
            for density in Density::ALL {
                let theme = Theme::new(identity, Variant::Light, density, 1.0);
                assert!(!AvatarSize::S20.two_initials(&theme), "one below 28");
                assert!(AvatarSize::S28.two_initials(&theme));
                assert_eq!(AvatarSize::S20.outline(&theme), None, "none below 24");
                let line = theme.line.avatar;
                let expect = (line > Pixels::ZERO).then_some(line);
                assert_eq!(AvatarSize::S24.outline(&theme), expect);
                assert_eq!(AvatarSize::S16.presence(&theme).badge, theme.size.dot);
                let row = presence_for(theme.size.avatar_24, &theme);
                assert_eq!(row.badge, theme.size.presence_row, "row avatars");
                let largest = AvatarSize::S96.presence(&theme);
                assert_eq!(Some(&largest), theme.size.presence.last());
                for size in AvatarSize::ALL {
                    let mark = size.presence(&theme);
                    let side = size.of(&theme);
                    assert!(mark.badge < side, "{size:?}: smaller than its face");
                    // The mark's inner edge (and its ring's) keeps out of the face's middle,
                    // where the initials are: from the row's face up (below it, §4's table
                    // puts a corner dot on one small initial; `size-avatar-20` shares the
                    // row's mark).
                    if side < theme.size.avatar_24 {
                        continue;
                    }
                    let inner = side + presence_hang(mark) - mark.badge;
                    assert!(
                        inner - mark.ring >= side * 0.5,
                        "{size:?} in {identity:?} {density:?}: the mark covers the initials"
                    );
                }
            }
        }
    }
}
