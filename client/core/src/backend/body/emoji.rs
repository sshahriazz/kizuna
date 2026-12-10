//! Whether a body is only emoji (docs/04 §8.8.2, "jumbo"): its emoji, as
//! grapheme clusters, when it holds nothing else but white space.
//!
//! Found by the shape of emoji sequences (Unicode's UTS #51): a flag (two
//! regional indicators), a keycap (`1️⃣`), or a pictograph with its
//! presentation selector, skin tone or tags, joined to more by zero-width
//! joiners (`👩‍💻`). The pictographs are the blocks Unicode gives emoji,
//! so this finds a few symbols that aren't (and the kit, which decides
//! with its picker data, draws those as text): it never misses one.

use std::iter::Peekable;

use super::JUMBO_MAX;
use super::form::{Block, Span};

/// The zero-width joiner, which joins pictographs into one emoji.
const ZWJ: char = '\u{200D}';
/// The emoji presentation selector.
const VS16: char = '\u{FE0F}';
/// The combining keycap.
const KEYCAP: char = '\u{20E3}';

/// The emoji of `blocks` when they are paragraphs of plain text holding
/// only emoji and white space: 1 to [`JUMBO_MAX`] of them, each as
/// written. Otherwise empty.
pub(super) fn only(blocks: &[Block]) -> Vec<String> {
    let mut texts: Vec<&str> = Vec::new();
    for block in blocks {
        let Block::Paragraph(spans) = block else {
            return Vec::new();
        };
        for span in spans {
            match span {
                Span::Text { text, marks } if marks.is_plain() => texts.push(text),
                _ => return Vec::new(),
            }
        }
        texts.push("\n");
    }
    clusters(texts.into_iter().flat_map(str::chars))
}

/// The emoji clusters of `chars` if it is only those and white space,
/// at most [`JUMBO_MAX`]; otherwise empty.
fn clusters(chars: impl Iterator<Item = char>) -> Vec<String> {
    let mut chars = chars.peekable();
    let mut found = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if found.len() == JUMBO_MAX {
            return Vec::new();
        }
        let Some(emoji) = cluster(c, &mut chars) else {
            return Vec::new();
        };
        found.push(emoji);
    }
    found
}

/// The emoji starting with `first`, with what belongs to it from `rest`;
/// `None` if `first` starts none.
fn cluster(first: char, rest: &mut Peekable<impl Iterator<Item = char>>) -> Option<String> {
    let mut emoji = String::from(first);
    if regional(first) {
        // A flag is two; one alone is a letter.
        emoji.push(rest.next_if(|&c| regional(c))?);
        return Some(emoji);
    }
    if matches!(first, '0'..='9' | '#' | '*') {
        // A keycap: the digit alone is text.
        if let Some(selector) = rest.next_if(|&c| c == VS16) {
            emoji.push(selector);
        }
        emoji.push(rest.next_if(|&c| c == KEYCAP)?);
        return Some(emoji);
    }
    if !pictographic(first) {
        return None;
    }
    loop {
        while let Some(m) = rest.next_if(|&c| modifier(c)) {
            emoji.push(m);
        }
        let Some(joiner) = rest.next_if(|&c| c == ZWJ) else {
            return Some(emoji);
        };
        emoji.push(joiner);
        // A joiner joins a pictograph, or this isn't an emoji.
        emoji.push(rest.next_if(|&c| pictographic(c))?);
    }
}

/// A regional indicator (half a flag).
fn regional(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// What follows a pictograph within its emoji: a presentation selector, a
/// skin tone, a tag (subdivision flags) or the keycap mark.
fn modifier(c: char) -> bool {
    matches!(
        c,
        '\u{FE0E}' | VS16 | KEYCAP | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}'
    )
}

/// A character Unicode may draw as an emoji (its pictographic blocks and
/// the older symbols it gave emoji forms).
fn pictographic(c: char) -> bool {
    matches!(
        c,
        '\u{A9}'
            | '\u{AE}'
            | '\u{203C}'
            | '\u{2049}'
            | '\u{2122}'
            | '\u{2139}'
            | '\u{2194}'..='\u{2199}'
            | '\u{21A9}'..='\u{21AA}'
            | '\u{231A}'..='\u{231B}'
            | '\u{2328}'
            | '\u{23CF}'
            | '\u{23E9}'..='\u{23F3}'
            | '\u{23F8}'..='\u{23FA}'
            | '\u{24C2}'
            | '\u{25AA}'..='\u{25AB}'
            | '\u{25B6}'
            | '\u{25C0}'
            | '\u{25FB}'..='\u{25FE}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2934}'..='\u{2935}'
            | '\u{2B05}'..='\u{2B07}'
            | '\u{2B1B}'..='\u{2B1C}'
            | '\u{2B50}'
            | '\u{2B55}'
            | '\u{3030}'
            | '\u{303D}'
            | '\u{3297}'
            | '\u{3299}'
            | '\u{1F000}'..='\u{1FAFF}'
            | '\u{1FC00}'..='\u{1FFFD}'
    )
}
