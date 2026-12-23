//! Person hues (docs/04 §2.1 "People", §2.2): sixteen slots for everyone else and one for you,
//! tuned in each identity for the four themes (G39, owner decision 15). A person's hue is the
//! colour they chose (`picture_colour`, a slot), else the slot a stable hash of their account
//! ID picks, so they keep it in every place and on every device. A workspace's icon takes the
//! same slots, or grey.

use gpui::Hsla;

use crate::Theme;

/// A person hue (docs/04 §2.2): one of sixteen slots, or yours. The same slot colours an
/// avatar's fallback fill (`avatar-1` … `avatar-16`, `avatar-self`) and, where names are coloured
/// by person, the name (`name-1` … `name-16`, `name-self`). A workspace's icon may also be grey
/// ([`Hue::Neutral`], its icon colour 0: [`Hue::icon_colour`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    /// A people slot, `0..16`: slots 0 to 5 are the six hues each identity had before G39 (a
    /// colour chosen then, and a workspace's icon colour, keep their look); 6 to 15 sit between.
    Slot(u8),
    /// You: the accent's hue, which no one else gets.
    You,
    /// Grey: a neutral tile (`text-secondary` on `bg-control`), for a workspace's icon only.
    Neutral,
}

impl Hue {
    /// How many people slots there are.
    pub const SLOTS: u8 = 16;

    /// Every hue: the sixteen slots, then yours.
    pub const ALL: [Self; 17] = {
        let mut all = [Self::You; 17];
        let mut n = 0;
        while n < Self::SLOTS {
            all[n as usize] = Self::Slot(n);
            n += 1;
        }
        all
    };

    /// The slot for an account `id`: FNV-1a (32-bit) over its bytes, so it is the same on every
    /// run, build and platform (std's hashers are seeded or may change).
    #[must_use]
    pub fn of(id: &str) -> Self {
        Self::Slot(Self::hashed(id, Self::SLOTS))
    }

    /// `id`'s slot of the first `slots`.
    fn hashed(id: &str, slots: u8) -> u8 {
        let mut hash: u32 = 0x811c_9dc5;
        for byte in id.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        // Always under `slots`, so the fallback never happens.
        u8::try_from(hash % u32::from(slots)).unwrap_or(0)
    }

    /// The people slots in `theme`'s hue order, going round from the accent: how a colour
    /// choice lists them (its part's §2 table).
    pub fn people_in_order(theme: &Theme) -> impl Iterator<Item = Self> + '_ {
        theme.people_order.iter().map(|&n| Self::Slot(n))
    }

    /// The avatar fallback fill: `avatar-1` … `avatar-16`, or `avatar-self`.
    #[must_use]
    pub const fn fill(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Slot(0) => c.avatar_1,
            Self::Slot(1) => c.avatar_2,
            Self::Slot(2) => c.avatar_3,
            Self::Slot(3) => c.avatar_4,
            Self::Slot(4) => c.avatar_5,
            Self::Slot(5) => c.avatar_6,
            Self::Slot(6) => c.avatar_7,
            Self::Slot(7) => c.avatar_8,
            Self::Slot(8) => c.avatar_9,
            Self::Slot(9) => c.avatar_10,
            Self::Slot(10) => c.avatar_11,
            Self::Slot(11) => c.avatar_12,
            Self::Slot(12) => c.avatar_13,
            Self::Slot(13) => c.avatar_14,
            Self::Slot(14) => c.avatar_15,
            Self::Slot(_) => c.avatar_16,
            Self::You => c.avatar_self,
            Self::Neutral => c.bg_control,
        }
    }

    /// The initials' colour on [`Self::fill`]: `text-on-avatar`, or `text-secondary` on the
    /// neutral tile (the neutral tag's pair, docs/04 §9.7).
    #[must_use]
    pub const fn ink(self, theme: &Theme) -> Hsla {
        match self {
            Self::Neutral => theme.colors.text_secondary,
            _ => theme.colors.text_on_avatar,
        }
    }

    /// The name colour, where names are coloured by person: `name-1` … `name-16`, or
    /// `name-self`.
    #[must_use]
    pub const fn name(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Slot(0) => c.name_1,
            Self::Slot(1) => c.name_2,
            Self::Slot(2) => c.name_3,
            Self::Slot(3) => c.name_4,
            Self::Slot(4) => c.name_5,
            Self::Slot(5) => c.name_6,
            Self::Slot(6) => c.name_7,
            Self::Slot(7) => c.name_8,
            Self::Slot(8) => c.name_9,
            Self::Slot(9) => c.name_10,
            Self::Slot(10) => c.name_11,
            Self::Slot(11) => c.name_12,
            Self::Slot(12) => c.name_13,
            Self::Slot(13) => c.name_14,
            Self::Slot(14) => c.name_15,
            Self::Slot(_) => c.name_16,
            Self::You => c.name_self,
            Self::Neutral => c.text_secondary,
        }
    }

    /// The fill's token name (`avatar-3`, `avatar-self`), as the contrast pairs write it.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Slot(0) => "avatar-1",
            Self::Slot(1) => "avatar-2",
            Self::Slot(2) => "avatar-3",
            Self::Slot(3) => "avatar-4",
            Self::Slot(4) => "avatar-5",
            Self::Slot(5) => "avatar-6",
            Self::Slot(6) => "avatar-7",
            Self::Slot(7) => "avatar-8",
            Self::Slot(8) => "avatar-9",
            Self::Slot(9) => "avatar-10",
            Self::Slot(10) => "avatar-11",
            Self::Slot(11) => "avatar-12",
            Self::Slot(12) => "avatar-13",
            Self::Slot(13) => "avatar-14",
            Self::Slot(14) => "avatar-15",
            Self::Slot(_) => "avatar-16",
            Self::You => "avatar-self",
            Self::Neutral => "bg-control",
        }
    }

    /// What the colour is called in `theme`'s identity ("Moss", "Grey"): a colour choice's
    /// words, from its part of docs/04.
    #[must_use]
    pub fn colour_name(self, theme: &Theme) -> &'static str {
        let names = &theme.hue_names;
        match self {
            Self::Slot(n) => names[usize::from(n.min(Self::SLOTS - 1))],
            Self::You => names[usize::from(Self::SLOTS)],
            Self::Neutral => "Grey",
        }
    }

    /// How many icon colours a workspace may have (the contract's `ICON_COLOURS`).
    pub const ICON_COLOURS: u32 = 8;
    /// Of those, how many are people slots (the first six).
    const ICON_SLOTS: u8 = 6;

    /// A workspace's icon colour `colour` (`0..`[`Self::ICON_COLOURS`], the v1 sample's order:
    /// grey, the accent's hue, then the first six people slots), or `None` past the palette.
    #[must_use]
    pub const fn icon_colour(colour: u32) -> Option<Self> {
        match colour {
            0 => Some(Self::Neutral),
            1 => Some(Self::You),
            // 2..8: slots 0 to 5 (`as u8` can't truncate below 8).
            #[allow(clippy::cast_possible_truncation)]
            2..8 => Some(Self::Slot((colour - 2) as u8)),
            _ => None,
        }
    }

    /// How many colours a person may choose for their initials: every people slot (the
    /// contract's 0 to 15).
    pub const PERSON_COLOURS: u32 = Self::SLOTS as u32;

    /// A person's chosen picture colour `colour` (`0..`[`Self::PERSON_COLOURS`]: the slot), or
    /// `None` past the palette.
    #[must_use]
    pub const fn person_colour(colour: u32) -> Option<Self> {
        if colour < Self::PERSON_COLOURS {
            // `as u8` can't truncate below 16.
            #[allow(clippy::cast_possible_truncation)]
            Some(Self::Slot(colour as u8))
        } else {
            None
        }
    }

    /// The colour a person would store to get this hue (`picture_colour`), if it is a slot.
    #[must_use]
    pub fn person_colour_value(self) -> Option<u32> {
        match self {
            Self::Slot(n) => Some(u32::from(n)),
            _ => None,
        }
    }

    /// A person's hue: their chosen colour `colour`, else the one their account `id` picks (a
    /// colour past the palette counts as none).
    #[must_use]
    pub fn of_person(id: &str, colour: Option<u32>) -> Self {
        colour
            .and_then(Self::person_colour)
            .unwrap_or_else(|| Self::of(id))
    }

    /// A workspace's hue: its chosen icon colour, or the one its ID picks when none is chosen
    /// (or one past the palette), of the six people hues a workspace may choose.
    #[must_use]
    pub fn of_workspace(id: &str, colour: Option<u32>) -> Self {
        colour
            .and_then(Self::icon_colour)
            .unwrap_or_else(|| Self::Slot(Self::hashed(id, Self::ICON_SLOTS)))
    }
}

#[cfg(test)]
#[path = "hue_tests.rs"]
mod tests;
