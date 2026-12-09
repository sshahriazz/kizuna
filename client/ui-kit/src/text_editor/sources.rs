//! The text to draw: each block of the document as one string with its styled runs, its
//! display map and its list marker, styled from the theme (docs/04 §9.3, *Rich text*).
//! Mentions are drawn as `@label`, composed text is drawn underlined at its place, and a
//! secret field draws each character as one `•`.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    Font, FontFeatures, FontStyle, FontWeight, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle,
};
use kizuna_rich_text::{Block, Editor, ListKind, MAX_INDENT, Marks, Preedit};

use super::display_map::{DisplayMap, LineBuilder};
use crate::Theme;

/// What a secret field shows for each character.
pub(super) const MASK: &str = "•";

/// Bullets by list level.
const BULLETS: [&str; 3] = ["•", "◦", "▪"];

/// List counters, one per level.
type Numbers = [u32; MAX_INDENT as usize + 1];

/// One block, ready to shape.
pub(super) struct Source {
    pub doc: Range<usize>,
    pub block: Block,
    pub text: SharedString,
    pub runs: Vec<TextRun>,
    pub map: DisplayMap,
    pub marker: Option<(SharedString, TextRun)>,
}

/// The faces and weights the editor draws in, from the theme's ramp: `body` (the element's
/// text style), `code`, and body's strong, mention and italic weights.
pub(super) struct Fonts {
    pub text: Font,
    pub code: Font,
    pub bold: FontWeight,
    pub mention: FontWeight,
    pub italic: Option<FontWeight>,
}

impl Fonts {
    /// `text` is the element's own font (the editor sets `body` on itself).
    pub fn new(text: Font, theme: &Theme) -> Self {
        let code = &theme.text.code;
        Self {
            text,
            code: Font {
                family: code.family.clone(),
                features: code.features.clone(),
                fallbacks: code.fallbacks.clone(),
                weight: code.weight,
                style: FontStyle::Normal,
            },
            bold: theme.text.body_strong.weight,
            mention: theme.text.body_mention.weight,
            italic: theme.text.body.italic_weight,
        }
    }
}

/// Where a run sits and how the field is.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub code_block: bool,
    pub quote: bool,
    pub disabled: bool,
}

/// The run for `len` bytes with `marks`: a mention chip, or text being composed.
fn run(
    theme: &Theme,
    fonts: &Fonts,
    place: Place,
    len: usize,
    marks: &Marks,
    mention: bool,
    composing: bool,
) -> TextRun {
    let c = &theme.colors;
    let inline_code = marks.code && !place.code_block;
    let mut font = if marks.code || place.code_block {
        fonts.code.clone()
    } else {
        fonts.text.clone()
    };
    let mut color = if place.code_block {
        c.code_text
    } else if place.quote {
        c.text_secondary
    } else {
        c.text_primary
    };
    let mut background = None;
    let mut underline = None;
    let line = |color| UnderlineStyle {
        color: Some(color),
        thickness: theme.line.text,
        wavy: false,
    };
    if inline_code {
        color = c.code_inline_text;
        background = Some(c.code_inline_bg);
    }
    if marks.spoiler {
        // The author reads it; the fill says it is hidden for others.
        background = Some(c.bg_pressed);
    }
    if marks.link.is_some() {
        color = c.accent_text;
        underline = Some(line(color));
    }
    if mention {
        font.weight = fonts.mention;
        color = c.mention_pill_text;
        background = Some(c.mention_pill_bg);
    } else if marks.bold && !(marks.code || place.code_block) {
        // The code face is never bold (docs/04 §3.2).
        font.weight = fonts.bold;
    }
    if marks.italic && !marks.code && !place.code_block {
        font.style = FontStyle::Italic;
        if !marks.bold
            && !mention
            && let Some(weight) = fonts.italic
        {
            font.weight = weight;
        }
    }
    if place.disabled {
        color = c.text_disabled;
    }
    if composing {
        underline = Some(line(color));
    }
    TextRun {
        len,
        font,
        color,
        background_color: background,
        underline,
        strikethrough: marks.strike.then_some(StrikethroughStyle {
            color: Some(color),
            thickness: theme.line.text,
        }),
    }
}

/// The blocks of `editor` as text to draw, with its composition (if any) at its place.
pub(super) fn sources(
    editor: &Editor,
    theme: &Theme,
    fonts: &Fonts,
    secret: bool,
    disabled: bool,
) -> Vec<Source> {
    let doc = editor.document();
    let text = doc.text();
    let preedit = editor.preedit();
    let mut numbers: Numbers = [0; MAX_INDENT as usize + 1];
    let typing_marks = editor.pending_marks();
    doc.lines()
        .iter()
        .map(|line| {
            let place = Place {
                code_block: line.block.is_code(),
                quote: line.block == Block::Quote,
                disabled,
            };
            let mut b = LineBuilder::default();
            let mut pending =
                preedit.filter(|p| line.range.contains(&p.at) || p.at == line.range.end);
            let compose = |b: &mut LineBuilder<TextRun>, p: &Preedit| {
                let r = run(
                    theme,
                    fonts,
                    place,
                    p.text.len(),
                    &typing_marks,
                    false,
                    true,
                );
                b.push(p.at..p.at, &p.text, r, true);
            };
            for span in &line.spans {
                let mut start = span.range.start;
                if let Some(p) = pending
                    && p.at >= start
                    && p.at < span.range.end
                    && (span.mention.is_none() || p.at == start)
                {
                    if p.at > start {
                        let r = run(theme, fonts, place, p.at - start, &span.marks, false, false);
                        b.push(start..p.at, slice(text, start..p.at), r, false);
                    }
                    compose(&mut b, p);
                    pending = None;
                    start = p.at;
                }
                match &span.mention {
                    Some(m) => {
                        let shown = m.display();
                        let r = run(theme, fonts, place, shown.len(), &span.marks, true, false);
                        b.push(span.range.clone(), &shown, r, true);
                    }
                    None if secret => {
                        for (i, ch) in slice(text, start..span.range.end).char_indices() {
                            let at = start + i;
                            let r = run(theme, fonts, place, MASK.len(), &span.marks, false, false);
                            b.push(at..at + ch.len_utf8(), MASK, r, true);
                        }
                    }
                    None if start < span.range.end => {
                        let range = start..span.range.end;
                        let r = run(theme, fonts, place, range.len(), &span.marks, false, false);
                        b.push(range.clone(), slice(text, range), r, false);
                    }
                    None => {}
                }
            }
            if let Some(p) = pending {
                compose(&mut b, p);
            }
            b.map.doc_end = line.range.end;
            b.map.disp_len = b.text.len();
            let marker = marker(&line.block, &mut numbers).map(|m| {
                let plain = Place {
                    code_block: false,
                    quote: false,
                    disabled,
                };
                let mut r = run(
                    theme,
                    fonts,
                    plain,
                    m.len(),
                    &Marks::default(),
                    false,
                    false,
                );
                if !disabled {
                    r.color = theme.colors.text_secondary;
                }
                // Numbers count in tabular figures (docs/04 §9.3, *Lists*).
                r.font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
                (SharedString::from(m), r)
            });
            Source {
                doc: line.range.clone(),
                block: line.block.clone(),
                text: b.text.into(),
                runs: b.runs,
                map: b.map,
                marker,
            }
        })
        .collect()
}

/// `text[range]`, or nothing if the range isn't on character boundaries (the model's spans
/// always are).
fn slice(text: &str, range: Range<usize>) -> &str {
    text.get(range).unwrap_or_default()
}

/// The bullet or number before a list item. `numbers` counts ordered items per level and
/// restarts when the list is interrupted.
pub(super) fn marker(block: &Block, numbers: &mut Numbers) -> Option<String> {
    let Block::List { kind, indent } = block else {
        *numbers = [0; MAX_INDENT as usize + 1];
        return None;
    };
    let level = usize::from(*indent).min(MAX_INDENT as usize);
    for deeper in numbers.iter_mut().skip(level + 1) {
        *deeper = 0;
    }
    let count = numbers.get_mut(level)?;
    Some(match kind {
        ListKind::Bullet => {
            *count = 0;
            BULLETS[level % BULLETS.len()].to_owned()
        }
        ListKind::Ordered => {
            *count += 1;
            format!("{count}.")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_numbers_count_per_level_and_restart_after_other_blocks() {
        let mut n = [0; MAX_INDENT as usize + 1];
        let ordered = |indent| Block::List {
            kind: ListKind::Ordered,
            indent,
        };
        let got: Vec<_> = [
            ordered(0),
            ordered(0),
            ordered(1),
            ordered(1),
            ordered(0),
            Block::Paragraph,
            ordered(0),
            Block::bullet(),
        ]
        .iter()
        .map(|b| marker(b, &mut n))
        .collect();
        let want = ["1.", "2.", "1.", "2.", "3.", "", "1.", "•"];
        assert_eq!(
            got.iter()
                .map(|m| m.as_deref().unwrap_or(""))
                .collect::<Vec<_>>(),
            want
        );
    }
}
