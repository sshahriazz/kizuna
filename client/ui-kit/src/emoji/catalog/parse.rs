//! Reads `assets/emoji/table.tsv` (its format is in `docs/design/kit_emoji.py`'s docstring).
//! A line the kit doesn't understand is skipped, so a newer table never stops the app.

use super::tone::{VS16, is_modifier};
use super::{Catalog, Emoji, FontBox, Group, Ref, SkinTone, Tones};

/// Separates the items of a list field (shortcodes have spaces, emoticons have `|`).
const ITEM: char = '\u{1f}';

/// The catalog the table describes.
pub(super) fn table(source: &str) -> Catalog {
    let mut catalog = Catalog::default();
    for line in source.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["F", upem, ascender, descender, advance] => {
                catalog.font = font_box(upem, ascender, descender, advance);
            }
            [
                kind @ ("E" | "V"),
                seq,
                group,
                name,
                keywords,
                shortcodes,
                emoticons,
                tones,
                glyph,
                animated,
            ] => {
                let Some(text) = sequence(seq) else {
                    continue;
                };
                let base = *kind == "E";
                let group = match (base, catalog.base.last()) {
                    (true, _) => group.parse::<usize>().ok().and_then(Group::at),
                    (false, Some(parent)) => Some(parent.group),
                    (false, None) => None,
                };
                let Some(group) = group else {
                    continue;
                };
                let emoji = Emoji {
                    text: text.into(),
                    name: (*name).into(),
                    keywords: if base { list(keywords) } else { Box::default() },
                    shortcodes: if base {
                        list(shortcodes)
                    } else {
                        Box::default()
                    },
                    emoticons: if base {
                        list(emoticons)
                    } else {
                        Box::default()
                    },
                    group,
                    tones: Tones::from_field(tones),
                    glyph: glyph.parse().unwrap_or(0),
                    animated: *animated == "1",
                    variants: (0, 0),
                    toned: [None; 5],
                };
                if base {
                    catalog.add_base(emoji);
                } else {
                    catalog.add_variant(emoji);
                }
            }
            _ => {}
        }
    }
    catalog
}

fn font_box(upem: &str, ascender: &str, descender: &str, advance: &str) -> Option<FontBox> {
    Some(FontBox {
        units_per_em: upem.parse().ok().filter(|u: &u16| *u > 0)?,
        ascender: ascender.parse().ok()?,
        descender: descender.parse().ok()?,
        advance: advance.parse().ok().filter(|a: &u16| *a > 0)?,
    })
}

/// `1f44b_1f3fd` as text.
fn sequence(seq: &str) -> Option<String> {
    seq.split('_')
        .map(|hex| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32))
        .collect()
}

fn list(field: &str) -> Box<[Box<str>]> {
    if field.is_empty() || field == "-" {
        return Box::default();
    }
    field.split(ITEM).map(Box::from).collect()
}

/// The one skin tone a variant is in, if every modifier it holds is the same tone.
fn single_tone(text: &str) -> Option<SkinTone> {
    let mut tones = text
        .chars()
        .filter(|c| is_modifier(*c))
        .map(SkinTone::of_modifier);
    let first = tones.next().flatten()?;
    tones.all(|t| t == Some(first)).then_some(first)
}

impl Catalog {
    fn index(&mut self, text: &str, r: Ref) {
        let bare: String = text.chars().filter(|c| *c != VS16).collect();
        for key in [text.to_owned(), bare] {
            self.longest = self.longest.max(key.chars().count());
            self.by_text.entry(key.into_boxed_str()).or_insert(r);
        }
    }

    fn add_base(&mut self, emoji: Emoji) {
        let r = Ref::Base(self.base.len() as u32);
        let at = self.variants.len() as u32;
        self.index(&emoji.text, r);
        self.base.push(Emoji {
            variants: (at, at),
            ..emoji
        });
    }

    /// A variant of the last base emoji: it joins that emoji's range, and becomes its emoji
    /// for a skin tone if it is in exactly one (both people in it, for two).
    fn add_variant(&mut self, emoji: Emoji) {
        let index = self.variants.len() as u32;
        let tone = single_tone(&emoji.text).and_then(SkinTone::index);
        self.index(&emoji.text, Ref::Variant(index));
        self.variants.push(emoji);
        if let Some(parent) = self.base.last_mut() {
            parent.variants.1 = index + 1;
            if let Some(t) = tone
                && parent.toned[t].is_none()
            {
                parent.toned[t] = Some(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "# a comment\n\
        F\t1024\t950\t-250\t1275\n\
        E\t1f44b\t1\twaving hand\thi\x1fwave\t:wave:\t\t1\t582\t1\n\
        V\t1f44b_1f3fb\t-\twaving hand: light skin tone\t-\t-\t-\t1\t583\t1\n\
        V\t1f44b_1f3fd\t-\twaving hand: medium skin tone\t-\t-\t-\t1\t585\t0\n\
        E\t2764_fe0f\t0\tred heart\tlove\t:red-heart:\t<3\t0\t40\t1\n\
        X\tsomething newer\n";

    #[test]
    fn a_table_reads_into_emoji_variants_and_lookups() {
        let c = table(SMALL);
        assert_eq!(c.all().len(), 2);
        let font = c.font().expect("the font line");
        assert_eq!((font.units_per_em, font.advance), (1024, 1275));
        let wave = c.base(0).expect("the hand");
        assert_eq!(wave.group, Group::People);
        let words: Vec<&str> = wave.keywords.iter().map(AsRef::as_ref).collect();
        assert_eq!(words, ["hi", "wave"]);
        assert_eq!(wave.variant_count(), 2);
        assert_eq!(wave.shortcode(), Some(":wave:"));
        let medium = c.toned(Ref::Base(0), SkinTone::Medium);
        assert_eq!(medium, Ref::Variant(1));
        assert_eq!(
            c.toned(Ref::Base(0), SkinTone::Dark),
            Ref::Base(0),
            "no such variant"
        );
        let toned = c.get(medium).expect("there");
        assert_eq!(
            toned.group,
            Group::People,
            "a variant is in its emoji's group"
        );
        assert!(!toned.animated);
        assert_eq!(
            c.find("❤"),
            Some(Ref::Base(1)),
            "found without its selector"
        );
        let heart = c.base(1).expect("the heart");
        assert_eq!(heart.emoticons.first().map(AsRef::as_ref), Some("<3"));
    }

    #[test]
    fn mixed_tones_are_not_a_tone() {
        let both_light = "\u{1f9d1}\u{1f3fb}\u{200d}\u{1f91d}\u{200d}\u{1f9d1}\u{1f3fb}";
        let light_and_dark = "\u{1f9d1}\u{1f3fb}\u{200d}\u{1f91d}\u{200d}\u{1f9d1}\u{1f3ff}";
        assert_eq!(single_tone(both_light), Some(SkinTone::Light));
        assert_eq!(single_tone(light_and_dark), None);
        assert_eq!(single_tone("\u{1f600}"), None);
    }
}
