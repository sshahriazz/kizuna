//! A community's category and primary language (follow-up of 4.8; owner
//! decision 2026-12-08): set by its owner in `UpdateWorkspace`, shown on
//! its Discover card and used as Discover's filters.
//!
//! - **Category:** one of a fixed list ([`Category::ALL`]), or none.
//! - **Language:** a BCP 47 tag, `language[-Script][-REGION][-variant…]`
//!   (`en`, `pt-BR`, `zh-Hant-TW`, `de-CH-1996`), stored in its canonical
//!   case ([`language_tag`]); extensions and private use aren't taken.

pub use super::generated::Category;

/// The longest language tag, in characters.
pub const LANGUAGE_TAG_MAX: usize = 35;

/// A language that isn't a BCP 47 tag.
pub const BAD_LANGUAGE: &str = "Use a language tag like en, pt-BR or zh-Hant.";
/// Someone other than the owner setting the category or language.
pub const LISTING_OWNER_ONLY: &str =
    "Only the owner can set the community's category and language.";
/// A category or language for a team (never listed in Discover).
pub const COMMUNITIES_ONLY: &str = "Only a community has a category and a language.";

impl Category {
    /// Every category, in the order the apps list them.
    pub const ALL: [Self; 11] = [
        Self::Gaming,
        Self::Technology,
        Self::Education,
        Self::Science,
        Self::ArtAndDesign,
        Self::Music,
        Self::Entertainment,
        Self::Sports,
        Self::Business,
        Self::Community,
        Self::Other,
    ];

    /// As stored (`directory.workspaces.settings.category`); `None` for
    /// unspecified (not given).
    #[must_use]
    pub const fn as_db(self) -> Option<&'static str> {
        Some(match self {
            Self::Unspecified => return None,
            Self::Gaming => "gaming",
            Self::Technology => "technology",
            Self::Education => "education",
            Self::Science => "science",
            Self::ArtAndDesign => "art_and_design",
            Self::Music => "music",
            Self::Entertainment => "entertainment",
            Self::Sports => "sports",
            Self::Business => "business",
            Self::Community => "community",
            Self::Other => "other",
        })
    }

    /// From the stored setting; missing or unknown is unspecified.
    #[must_use]
    pub fn from_db(value: Option<&str>) -> Self {
        value
            .and_then(|v| Self::ALL.into_iter().find(|c| c.as_db() == Some(v)))
            .unwrap_or(Self::Unspecified)
    }

    /// Its name as the apps show it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unspecified => "",
            Self::Gaming => "Gaming",
            Self::Technology => "Technology",
            Self::Education => "Education",
            Self::Science => "Science",
            Self::ArtAndDesign => "Art & Design",
            Self::Music => "Music",
            Self::Entertainment => "Entertainment",
            Self::Sports => "Sports",
            Self::Business => "Business",
            Self::Community => "Community",
            Self::Other => "Other",
        }
    }
}

fn alpha(s: &str, lens: std::ops::RangeInclusive<usize>) -> bool {
    lens.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic())
}

fn variant(s: &str) -> bool {
    let alnum = s.bytes().all(|b| b.is_ascii_alphanumeric());
    alnum && ((5..=8).contains(&s.len()) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit()))
}

/// `raw` (trimmed) as a BCP 47 language tag in its canonical case
/// (language lower case, Script title case, REGION upper case, variants
/// lower case); empty stays empty (none).
///
/// # Errors
/// [`BAD_LANGUAGE`] for anything else.
pub fn language_tag(raw: &str) -> Result<String, &'static str> {
    let tag = raw.trim();
    if tag.is_empty() {
        return Ok(String::new());
    }
    if tag.chars().count() > LANGUAGE_TAG_MAX || !tag.is_ascii() {
        return Err(BAD_LANGUAGE);
    }
    let mut parts = tag.split('-').peekable();
    let language = parts.next().unwrap_or_default();
    if !alpha(language, 2..=3) {
        return Err(BAD_LANGUAGE);
    }
    let mut out = language.to_ascii_lowercase();
    if let Some(script) = parts.next_if(|p| alpha(p, 4..=4)) {
        out.push('-');
        out.push_str(&script[..1].to_ascii_uppercase());
        out.push_str(&script[1..].to_ascii_lowercase());
    }
    if let Some(region) = parts
        .next_if(|p| alpha(p, 2..=2) || (p.len() == 3 && p.bytes().all(|b| b.is_ascii_digit())))
    {
        out.push('-');
        out.push_str(&region.to_ascii_uppercase());
    }
    let mut seen = Vec::new();
    for v in parts {
        let v = v.to_ascii_lowercase();
        if !variant(&v) || seen.contains(&v) {
            return Err(BAD_LANGUAGE);
        }
        out.push('-');
        out.push_str(&v);
        seen.push(v);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_round_trip_as_stored() {
        for c in Category::ALL {
            assert_eq!(Category::from_db(c.as_db()), c);
            assert!(!c.label().is_empty());
        }
        assert_eq!(Category::Unspecified.as_db(), None);
        assert_eq!(Category::from_db(Some("cooking")), Category::Unspecified);
        assert_eq!(Category::ArtAndDesign.label(), "Art & Design");
    }

    #[test]
    fn language_tags_are_checked_and_put_in_canonical_case() {
        for (raw, tag) in [
            ("en", "en"),
            (" EN ", "en"),
            ("pt-br", "pt-BR"),
            ("zh-hant", "zh-Hant"),
            ("ZH-HANT-tw", "zh-Hant-TW"),
            ("es-419", "es-419"),
            ("de-CH-1996", "de-CH-1996"),
            ("sl-rozaj-biske", "sl-rozaj-biske"),
            ("", ""),
        ] {
            assert_eq!(language_tag(raw), Ok(tag.to_owned()), "{raw}");
        }
        for bad in [
            "e",
            "english",
            "en_US",
            "en-",
            "en--us",
            "en-u-ca-gregory",
            "x-private",
            "en-US-US",
            "de-1996-1996",
            "fr-123456789",
            "日本語",
            &"en-".repeat(20),
        ] {
            assert_eq!(language_tag(bad), Err(BAD_LANGUAGE), "{bad}");
        }
    }
}
