//! Links written in text (`https://kizuna.app/notes`), found the way the
//! server finds them for link cards (the contract's `link_cards::links`),
//! so a body links what its cards show: in each word (split at white
//! space, `<` and `>`), from `https://` or `http://` to the word's end,
//! less the punctuation that ends a sentence or closes a bracket; longer
//! than the scheme, and at most `LINK_MAX` characters. The caller leaves
//! out code and spoilers.

use kizuna_contract_messaging::formatting::LINK_MAX;

/// Characters that end a link written in text when they are its last
/// (the server's own list).
const TRAILING: &[char] = &[
    '.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"', '>', '*', '_',
];

/// `text` in pieces, in order, each with its link (`None`: plain text).
/// No piece is empty; together they are `text`.
pub(super) fn split(text: &str) -> Vec<(&str, Option<&str>)> {
    let mut pieces = Vec::new();
    // Where the text not yet in a piece starts, and the word being read.
    let mut from = 0;
    let mut word: Option<usize> = None;
    // One boundary past the end ends the last word.
    let ends = text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')));
    for (at, c) in ends {
        let boundary = c.is_whitespace() || c == '<' || c == '>';
        match (boundary, word) {
            (false, None) => word = Some(at),
            (true, Some(start)) => {
                word = None;
                let Some((link_start, link_end)) = text.get(start..at).and_then(link_in) else {
                    continue;
                };
                let (a, b) = (start + link_start, start + link_end);
                if let (Some(before), Some(link)) = (text.get(from..a), text.get(a..b)) {
                    pieces.push((before, None));
                    pieces.push((link, Some(link)));
                    from = b;
                }
            }
            _ => {}
        }
    }
    pieces.push((text.get(from..).unwrap_or_default(), None));
    pieces.retain(|(piece, _)| !piece.is_empty());
    pieces
}

/// Where the link in `word` starts and ends (bytes), if it has one.
fn link_in(word: &str) -> Option<(usize, usize)> {
    let start = word.find("https://").or_else(|| word.find("http://"))?;
    let link = word.get(start..)?.trim_end_matches(TRAILING);
    let long_enough = link.len() > "https://".len();
    (long_enough && link.chars().count() <= LINK_MAX).then_some((start, start + link.len()))
}
