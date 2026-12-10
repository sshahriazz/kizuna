//! The emoji the build knows (docs/04 §8.8.1, §8.8.4): every emoji of the pinned picker data
//! (Emoji 16.0, 1,749 in 9 groups) with its CLDR name and keywords, its shortcodes and
//! emoticons, its skin-tone and other variants, the glyph that draws its still in the pinned
//! `Noto-COLRv1.ttf`, and whether Noto animates it.
//!
//! The table is `assets/emoji/table.tsv`, written by `docs/design/kit_emoji.py` from the pinned
//! sources (its manifest has their hashes); it is read once, the first time an emoji is looked
//! up. Sequences are looked up fully qualified (with U+FE0F where Unicode gives one) or bare
//! (without), so ❤ and ❤️ are one emoji.

mod parse;
mod tone;

use std::collections::HashMap;
use std::sync::OnceLock;

pub use tone::{SkinTone, Tones};

/// The table, as the asset build wrote it.
const TABLE: &str = include_str!("../../../assets/emoji/table.tsv");

/// The most emoji a message may hold and still be shown large (jumbo, §8.8.2).
pub const JUMBO_MAX: usize = 10;

/// A group of the picker data, in its order (§8.8.4's table, rows 2–10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    Smileys,
    People,
    Animals,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
}

impl Group {
    pub const ALL: [Self; 9] = [
        Self::Smileys,
        Self::People,
        Self::Animals,
        Self::Food,
        Self::Travel,
        Self::Activities,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
    ];

    /// The group at `index` in the picker data's order.
    #[must_use]
    pub fn at(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Its heading in the picker, and its tab's name.
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Smileys => "Smileys and emotion",
            Self::People => "People",
            Self::Animals => "Animals and nature",
            Self::Food => "Food and drink",
            Self::Travel => "Travel and places",
            Self::Activities => "Activities",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
            Self::Flags => "Flags",
        }
    }
}

/// The font metrics that put a glyph in a square box (the asset build reads them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontBox {
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    /// Every emoji glyph's advance, in font units.
    pub advance: u16,
}

/// One emoji: a base emoji of the picker, or one of its variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    /// The fully-qualified sequence: what the app sends and draws.
    pub text: Box<str>,
    /// Its CLDR name ("waving hand: medium skin tone"): its accessible name.
    pub name: Box<str>,
    /// CLDR keywords, lower case (base emoji only).
    pub keywords: Box<[Box<str>]>,
    /// The picker data's shortcodes, colons included (`:smile:`); the first is shown.
    pub shortcodes: Box<[Box<str>]>,
    /// Emoticons that find it (`:)`).
    pub emoticons: Box<[Box<str>]>,
    pub group: Group,
    /// Which skin tones it takes.
    pub tones: Tones,
    /// Its still's glyph in the pinned font.
    pub glyph: u32,
    /// Noto animates it (its Lottie file is in the build's list).
    pub animated: bool,
    /// Variants (base emoji: a range of [`Catalog::variant`]; a variant: empty).
    variants: (u32, u32),
    /// The variant for each skin tone, light to dark (base emoji that take one).
    toned: [Option<u32>; 5],
}

impl Emoji {
    /// Its first shortcode, as the preview and the reaction tooltip show it.
    #[must_use]
    pub fn shortcode(&self) -> Option<&str> {
        self.shortcodes.first().map(AsRef::as_ref)
    }

    /// How many variants it has.
    #[must_use]
    pub const fn variant_count(&self) -> usize {
        (self.variants.1 - self.variants.0) as usize
    }
}

/// Where an emoji sits in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ref {
    /// A base emoji, by its picker position (0 is the first smiley).
    Base(u32),
    /// A variant.
    Variant(u32),
}

/// Every emoji the build knows.
#[derive(Debug, Default)]
pub struct Catalog {
    font: Option<FontBox>,
    base: Vec<Emoji>,
    variants: Vec<Emoji>,
    by_text: HashMap<Box<str>, Ref>,
    /// The most code points in a sequence, for [`Catalog::split`].
    longest: usize,
}

/// The build's table, read on first use.
#[must_use]
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| parse::table(TABLE))
}

impl Catalog {
    /// The pinned font's box metrics (`None` in an empty table).
    #[must_use]
    pub const fn font(&self) -> Option<FontBox> {
        self.font
    }

    /// Base emoji, in picker order.
    #[must_use]
    pub fn all(&self) -> &[Emoji] {
        &self.base
    }

    /// The base emoji of `group`, in picker order.
    pub fn group(&self, group: Group) -> impl Iterator<Item = (u32, &Emoji)> + '_ {
        self.base
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.group == group)
            .map(|(i, e)| (i as u32, e))
    }

    #[must_use]
    pub fn base(&self, index: u32) -> Option<&Emoji> {
        self.base.get(index as usize)
    }

    #[must_use]
    pub fn variant(&self, index: u32) -> Option<&Emoji> {
        self.variants.get(index as usize)
    }

    /// The emoji `r` names.
    #[must_use]
    pub fn get(&self, r: Ref) -> Option<&Emoji> {
        match r {
            Ref::Base(i) => self.base(i),
            Ref::Variant(i) => self.variant(i),
        }
    }

    /// Where the emoji written `text` is, fully qualified or bare; `None` for anything the
    /// build doesn't know (a newer emoji, a letter).
    #[must_use]
    pub fn find(&self, text: &str) -> Option<Ref> {
        self.by_text.get(text).copied().or_else(|| {
            let bare: String = text.chars().filter(|c| *c != tone::VS16).collect();
            self.by_text.get(bare.as_str()).copied()
        })
    }

    /// The emoji written `text`.
    #[must_use]
    pub fn lookup(&self, text: &str) -> Option<&Emoji> {
        self.find(text).and_then(|r| self.get(r))
    }

    /// `emoji`'s variants, in the picker data's order (skin tones, genders, directions).
    pub fn variants_of<'a>(&'a self, emoji: &Emoji) -> impl Iterator<Item = (Ref, &'a Emoji)> {
        let (from, to) = emoji.variants;
        (from..to).filter_map(move |i| self.variant(i).map(|e| (Ref::Variant(i), e)))
    }

    /// The variants popover's choices for base emoji `base` (§8.8.4): every form the picker
    /// data lists, the base first then its variants in the data's order (6 for one person's
    /// tones, 18 with genders, 26 for two people, 36 with directions). Empty when it has no
    /// variants.
    pub fn choices_of(&self, base: Ref) -> impl Iterator<Item = (Ref, &Emoji)> + '_ {
        let entry = self.get(base).filter(|e| e.variant_count() > 0);
        let variants = entry.into_iter().flat_map(move |e| self.variants_of(e));
        entry.map(|e| (base, e)).into_iter().chain(variants)
    }

    /// `base` in `tone`: its variant for that tone (both people, for two), or itself.
    #[must_use]
    pub fn toned(&self, base: Ref, tone: SkinTone) -> Ref {
        let Some(emoji) = self.get(base) else {
            return base;
        };
        tone.index()
            .and_then(|t| emoji.toned[t])
            .map_or(base, Ref::Variant)
    }

    /// The emoji of a message body that is only emoji and spaces (jumbo, §8.8.2): 1 to
    /// [`JUMBO_MAX`] emoji the build knows, matched longest first ([`Self::qualified`]: "©",
    /// "™" or "♥" without U+FE0F, which fonts draw as text, keep the message text; "❤‍🔥"
    /// without it doesn't). `None` if there are more, none, or anything else (a word, a
    /// mention, an emoji the build doesn't know).
    #[must_use]
    pub fn jumbo(&self, body: &str) -> Option<Vec<Ref>> {
        let found = self.split(body)?;
        (1..=JUMBO_MAX).contains(&found.len()).then_some(found)
    }

    /// The emoji written `text` in a form drawn as emoji: a sequence (ZWJ, keycap, flag) with
    /// or without its U+FE0F, which fonts draw as emoji either way; a lone code point only in
    /// its fully-qualified form ("©" alone is text, "©️" is emoji).
    fn qualified(&self, text: &str) -> Option<Ref> {
        let r = self.find(text)?;
        let lone = text.chars().filter(|c| *c != tone::VS16).nth(1).is_none();
        (!lone || self.get(r).is_some_and(|e| &*e.text == text)).then_some(r)
    }

    /// `body` as emoji the build knows and spaces, or `None`.
    fn split(&self, body: &str) -> Option<Vec<Ref>> {
        let mut out = Vec::new();
        let mut rest = body.trim_start();
        while !rest.is_empty() {
            let ends: Vec<usize> = rest
                .char_indices()
                .map(|(i, c)| i + c.len_utf8())
                .take(self.longest.max(1))
                .collect();
            let (end, found) = ends
                .iter()
                .rev()
                .find_map(|&end| self.qualified(&rest[..end]).map(|r| (end, r)))?;
            out.push(found);
            if out.len() > JUMBO_MAX {
                return None;
            }
            // A trailing VS16 the table's form doesn't have belongs to the emoji.
            rest = rest[end..].strip_prefix(tone::VS16).unwrap_or(&rest[end..]);
            rest = rest.trim_start();
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds_the_picker_data() {
        let c = catalog();
        assert_eq!(c.all().len(), 1_749, "Emoji 16.0's picker entries");
        let counts: Vec<usize> = Group::ALL.iter().map(|g| c.group(*g).count()).collect();
        assert_eq!(counts, [249, 110, 223, 132, 122, 117, 266, 260, 270]);
        let animated = |g| c.group(g).filter(|(_, e)| e.animated).count();
        assert_eq!(animated(Group::Smileys), 235, "§8.8.4's count");
        assert_eq!(
            c.all().iter().filter(|e| e.tones != Tones::None).count(),
            151,
            "the emoji with skin tones (4 more have gender variants only)"
        );
        assert!(c.font().is_some_and(|f| f.units_per_em > 0));
    }

    #[test]
    fn a_heart_is_one_emoji_with_or_without_its_selector() {
        let c = catalog();
        let full = c.find("❤️").expect("the red heart");
        assert_eq!(c.find("❤"), Some(full), "❤ and ❤️ are one emoji");
        let heart = c.get(full).expect("there");
        assert_eq!(&*heart.text, "❤\u{fe0f}", "sent fully qualified");
        assert_eq!(&*heart.name, "red heart");
        assert_eq!(
            c.find("é"),
            None,
            "a letter is not an emoji the build knows"
        );
    }

    #[test]
    fn tones_pick_the_variant_and_two_people_share_one() {
        let c = catalog();
        let wave = c.find("👋").expect("waving hand");
        let medium = c.toned(wave, SkinTone::Medium);
        let toned = c.get(medium).expect("a variant");
        assert_eq!(&*toned.name, "waving hand: medium skin tone");
        assert_eq!(c.toned(wave, SkinTone::Default), wave);
        let pair = c.find("🧑‍🤝‍🧑").expect("people holding hands");
        let dark = c.get(c.toned(pair, SkinTone::Dark)).expect("a variant");
        assert_eq!(
            dark.text.matches('\u{1f3ff}').count(),
            2,
            "both people take it"
        );
        let face = c.find("😀").expect("grinning face");
        assert_eq!(c.toned(face, SkinTone::Dark), face, "no tone to take");
    }

    #[test]
    fn the_variants_popover_lists_the_base_first() {
        let c = catalog();
        let count = |text: &str| c.find(text).map(|r| c.choices_of(r).count());
        assert_eq!(count("👍"), Some(6), "the base and five tones");
        let first = c.find("👍").and_then(|r| c.choices_of(r).next());
        assert_eq!(first.map(|(_, e)| &*e.text), Some("👍"));
        let mut sizes: Vec<usize> = c
            .all()
            .iter()
            .filter_map(|e| count(&e.text))
            .filter(|n| *n > 0)
            .collect();
        sizes.sort_unstable();
        sizes.dedup();
        assert_eq!(
            sizes,
            [3, 6, 18, 26, 36],
            "§8.8.4's counts (3: genders only)"
        );
        assert_eq!(count("😀"), Some(0), "no variants, no popover");
    }

    #[test]
    fn jumbo_is_one_to_ten_known_emoji_and_spaces() {
        let c = catalog();
        assert_eq!(c.jumbo("🎉").map(|v| v.len()), Some(1));
        assert_eq!(c.jumbo(" 🎉 🎉🙂 ").map(|v| v.len()), Some(3));
        assert_eq!(
            c.jumbo("\u{1f9d1}\u{200d}\u{1f9d1}\u{200d}\u{1f9d2}")
                .map(|v| v.len()),
            Some(1),
            "a ZWJ family is one"
        );
        assert_eq!(c.jumbo("🇯🇵🇫🇷").map(|v| v.len()), Some(2), "two flags");
        assert_eq!(c.jumbo(&"🎉".repeat(10)).map(|v| v.len()), Some(10));
        assert_eq!(c.jumbo(&"🎉".repeat(11)), None, "eleven stay text");
        assert_eq!(c.jumbo("🎉 yay"), None, "a word keeps it text");
        assert_eq!(c.jumbo(""), None);
        for text_style in ["©", "™", "♥", "↔", "❤"] {
            assert_eq!(
                c.jumbo(text_style),
                None,
                "{text_style} without U+FE0F stays text"
            );
        }
        assert_eq!(
            c.jumbo("©\u{fe0f}").map(|v| v.len()),
            Some(1),
            "©️ is jumbo"
        );
        assert_eq!(c.jumbo("❤\u{fe0f}❤\u{fe0f}").map(|v| v.len()), Some(2));
        assert_eq!(c.jumbo("   "), None);
    }

    #[test]
    fn jumbo_takes_a_sequence_without_its_fe0f_but_not_a_lone_character() {
        let c = catalog();
        let one = |text: &str| c.jumbo(text).map(|v| v.len());
        for (sequence, full) in [
            ("❤\u{200d}🔥", "❤\u{fe0f}\u{200d}🔥"),
            ("🏳\u{200d}🌈", "🏳\u{fe0f}\u{200d}🌈"),
            // Qualified in part: the transgender flag has two.
            ("🏳\u{fe0f}\u{200d}⚧", "🏳\u{fe0f}\u{200d}⚧\u{fe0f}"),
            ("👁\u{200d}🗨", "👁\u{fe0f}\u{200d}🗨\u{fe0f}"),
            ("#\u{20e3}", "#\u{fe0f}\u{20e3}"),
            ("1\u{20e3}", "1\u{fe0f}\u{20e3}"),
        ] {
            assert_eq!(one(sequence), Some(1), "{sequence:?} is jumbo");
            assert_eq!(
                c.jumbo(sequence),
                c.jumbo(full),
                "{sequence:?} is the same emoji as {full:?}"
            );
        }
        assert_eq!(
            one("❤\u{200d}🔥 🏳\u{200d}🌈 ❤\u{fe0f}"),
            Some(3),
            "with others"
        );
        for lone in ["❤", "🏳", "#", "1", "©", "☺"] {
            assert_eq!(one(lone), None, "{lone:?} alone stays text");
        }
        assert_eq!(one("❤\u{200d}"), None, "a ZWJ left hanging is no emoji");
    }
}
