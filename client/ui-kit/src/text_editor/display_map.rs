//! Document offsets of one line against the offsets of the text drawn for it. Mentions are
//! drawn as `@label` chips and composed text sits at the caret without being in the document,
//! so the two differ; atomic pieces (chips, composed text, a secret's dots) are never split.

use std::ops::Range;

/// A piece of a line: document bytes and the display bytes drawn for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub doc: Range<usize>,
    pub disp: Range<usize>,
    pub atomic: bool,
}

/// Maps document offsets of one line to offsets in its drawn text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DisplayMap {
    pub pieces: Vec<Piece>,
    pub doc_end: usize,
    pub disp_len: usize,
}

impl DisplayMap {
    /// Where document offset `doc` is drawn. Inside an atomic piece: its start.
    pub fn to_display(&self, doc: usize) -> usize {
        for p in &self.pieces {
            if doc < p.doc.end || doc == p.doc.start {
                return if p.atomic {
                    p.disp.start
                } else {
                    p.disp.start + doc.saturating_sub(p.doc.start)
                };
            }
        }
        self.disp_len
    }

    /// The document offset drawn at display offset `disp`. Inside a chip: its nearer edge.
    pub fn to_doc(&self, disp: usize) -> usize {
        for p in &self.pieces {
            if disp < p.disp.end || disp == p.disp.start {
                if !p.atomic {
                    return p.doc.start + disp.saturating_sub(p.disp.start);
                }
                let past_half = disp.saturating_sub(p.disp.start) * 2 > p.disp.len();
                return if past_half { p.doc.end } else { p.doc.start };
            }
        }
        self.doc_end
    }
}

/// Builds one line's drawn text, its runs and its map, piece by piece.
#[derive(Default)]
pub(super) struct LineBuilder<R> {
    pub text: String,
    pub runs: Vec<R>,
    pub map: DisplayMap,
}

impl<R> LineBuilder<R> {
    /// Draws `shown` for the document bytes `doc`, styled by `run`.
    pub fn push(&mut self, doc: Range<usize>, shown: &str, run: R, atomic: bool) {
        let start = self.text.len();
        self.text.push_str(shown);
        self.map.pieces.push(Piece {
            doc,
            disp: start..self.text.len(),
            atomic,
        });
        if !shown.is_empty() {
            self.runs.push(run);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(doc: Range<usize>, disp: Range<usize>, atomic: bool) -> Piece {
        Piece { doc, disp, atomic }
    }

    #[test]
    fn display_map_turns_chips_and_composition_into_whole_steps() {
        // "a" + mention (3 bytes, shown as "@Mei") + "b"
        let map = DisplayMap {
            pieces: vec![
                piece(0..1, 0..1, false),
                piece(1..4, 1..5, true),
                piece(4..5, 5..6, false),
            ],
            doc_end: 5,
            disp_len: 6,
        };
        assert_eq!(map.to_display(1), 1);
        assert_eq!(map.to_display(4), 5);
        assert_eq!(map.to_display(5), 6);
        assert_eq!(map.to_doc(2), 1, "left half of a chip snaps to its start");
        assert_eq!(map.to_doc(4), 4, "right half snaps to its end");
        assert_eq!(map.to_doc(6), 5);
        // Composition "にほ" (6 bytes) at offset 1 of "ab".
        let composing = DisplayMap {
            pieces: vec![
                piece(0..1, 0..1, false),
                piece(1..1, 1..7, true),
                piece(1..2, 7..8, false),
            ],
            doc_end: 2,
            disp_len: 8,
        };
        assert_eq!(composing.to_display(1), 1);
        assert_eq!(composing.to_display(2), 8);
        assert_eq!(composing.to_doc(4), 1);
    }

    #[test]
    fn the_builder_maps_every_piece_and_skips_empty_runs() {
        let mut b = LineBuilder::<&str>::default();
        b.push(0..2, "hi", "plain", false);
        b.push(2..2, "", "nothing", true);
        b.push(2..5, "@Mei", "chip", true);
        assert_eq!(b.text, "hi@Mei");
        assert_eq!(b.runs, ["plain", "chip"]);
        assert_eq!(b.map.pieces.len(), 3);
        assert_eq!(b.map.pieces[2].disp, 2..6);
    }
}
