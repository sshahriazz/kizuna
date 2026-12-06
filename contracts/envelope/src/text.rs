//! Rules for text people write, shared by every contract that takes it
//! (message bodies, names, titles).

/// Whether `c` is an invisible format character (Unicode category Cf) user text (a
/// message body, a name) may not carry. Refused: the bidi embeddings, overrides and
/// isolates (U+202A–202E, U+2066–2069, U+061C), which can make text read
/// differently from what it says, and the other invisible ones (zero-width
/// space, word joiner, soft hyphen, BOM, interlinear annotation, …),
/// which hide differences between look-alike text. Allowed, because real
/// text needs them: ZWNJ and ZWJ (U+200C, U+200D: emoji sequences, Indic
/// and Persian scripts), the left-to-right and right-to-left marks (U+200E,
/// U+200F: mixed-direction text; they reorder nothing beyond themselves),
/// and the tag characters (U+E0020–E007F: subdivision flags such as
/// Scotland's).
#[must_use]
pub fn hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
    )
}

/// `raw` as a short line kept: trimmed, at most `max` characters, no
/// control characters (tabs and line breaks included) and no hidden ones
/// ([`hidden_format`]). Empty stays empty (the caller decides whether
/// that is allowed).
///
/// # Errors
/// `too_long` past `max`; a fixed message for control or hidden
/// characters.
pub fn line(raw: &str, max: usize, too_long: &'static str) -> Result<String, &'static str> {
    let text = raw.trim();
    if text.chars().count() > max {
        return Err(too_long);
    }
    if text.chars().any(char::is_control) {
        return Err("Use a single line without control characters.");
    }
    if text.chars().any(hidden_format) {
        return Err("Remove the hidden characters.");
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_trimmed_short_and_visible() {
        assert_eq!(line("  Ada  ", 5, "long"), Ok("Ada".into()));
        assert_eq!(line("", 5, "long"), Ok(String::new()));
        assert_eq!(line("abcdef", 5, "long"), Err("long"));
        assert_eq!(
            line("日本語です", 5, "long"),
            Ok("日本語です".into()),
            "characters, not bytes"
        );
        assert!(line("a\nb", 5, "long").is_err());
        assert!(line("a\u{202E}b", 5, "long").is_err());
        assert!(
            line("👩\u{200D}💻", 5, "long").is_ok(),
            "ZWJ sequences are text"
        );
    }
}
