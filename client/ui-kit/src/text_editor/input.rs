//! Input methods (IME, dictation, the emoji picker, accents by press and hold): GPUI's
//! `EntityInputHandler`, over the text plus the composition, in UTF-16 offsets. Text being
//! composed is kept beside the document ([`kizuna_rich_text::Preedit`]) and drawn underlined
//! at its place; it joins the document only when the input method commits it.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window,
    point, size,
};

use super::TextEditor;
use crate::clipboard;

/// The byte offset of UTF-16 offset `utf16` in `s` (its end when past it).
pub(super) fn utf16_to_utf8(s: &str, utf16: usize) -> usize {
    let mut count = 0;
    for (i, c) in s.char_indices() {
        if count >= utf16 {
            return i;
        }
        count += c.len_utf16();
    }
    s.len()
}

/// The UTF-16 offset of byte offset `utf8` in `s`.
pub(super) fn utf8_to_utf16(s: &str, utf8: usize) -> usize {
    s.char_indices()
        .take_while(|(i, _)| *i < utf8)
        .map(|(_, c)| c.len_utf16())
        .sum()
}

impl TextEditor {
    /// What the input method sees: the text with the composition at its place.
    fn input_text(&self) -> String {
        let text = self.editor.text();
        match self.editor.preedit() {
            Some(p) => {
                let at = p.at.min(text.len());
                let (before, after) = text.split_at_checked(at).unwrap_or((text, ""));
                format!("{before}{}{after}", p.text)
            }
            None => text.to_owned(),
        }
    }

    fn input_to_doc(&self, offset: usize) -> usize {
        match self.editor.preedit() {
            Some(p) if offset >= p.at + p.text.len() => offset - p.text.len(),
            Some(p) if offset > p.at => p.at,
            _ => offset,
        }
    }

    fn doc_to_input(&self, doc: usize) -> usize {
        match self.editor.preedit() {
            Some(p) if doc > p.at => doc + p.text.len(),
            _ => doc,
        }
    }

    fn doc_range(&self, utf16: &Range<usize>) -> Range<usize> {
        let input = self.input_text();
        self.input_to_doc(utf16_to_utf8(&input, utf16.start))
            ..self.input_to_doc(utf16_to_utf8(&input, utf16.end))
    }

    /// Where input offset `offset` is drawn, relative to the text origin.
    fn input_point(&self, offset: usize) -> Option<Point<Pixels>> {
        let laid = self.layout.as_ref()?;
        if let Some(p) = self.editor.preedit()
            && (p.at..=p.at + p.text.len()).contains(&offset)
        {
            let line = laid.line_of(p.at)?;
            let disp = line.map.to_display(p.at) + (offset - p.at);
            return Some(laid.point_for_display(line, disp));
        }
        laid.point_for(self.input_to_doc(offset))
    }
}

impl EntityInputHandler for TextEditor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        // A secret is never handed out, not even to the system's Look Up or Services.
        if self.secret {
            return None;
        }
        let input = self.input_text();
        let start = utf16_to_utf8(&input, range.start);
        let end = utf16_to_utf8(&input, range.end).max(start);
        adjusted.replace(utf8_to_utf16(&input, start)..utf8_to_utf16(&input, end));
        input.get(start..end).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let input = self.input_text();
        if let Some(p) = self.editor.preedit() {
            return Some(UTF16Selection {
                range: utf8_to_utf16(&input, p.at + p.selected.start)
                    ..utf8_to_utf16(&input, p.at + p.selected.end),
                reversed: false,
            });
        }
        let sel = self.editor.selection();
        let r = sel.range();
        Some(UTF16Selection {
            range: utf8_to_utf16(&input, r.start)..utf8_to_utf16(&input, r.end),
            reversed: sel.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let p = self.editor.preedit()?;
        let input = self.input_text();
        Some(utf8_to_utf16(&input, p.at)..utf8_to_utf16(&input, p.at + p.text.len()))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        if let Some(text) = self.editor.preedit().map(|p| p.text.clone()) {
            self.apply(window, cx, false, |this| this.editor.commit_preedit(&text));
        }
    }

    /// The platform's own paste (the web's): through the same path as ⌘V, so formatting
    /// rules and secret fields hold.
    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.editable() {
            self.paste_clip(&clipboard::clip_of(&item), false, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Tab is a key, never text: where no one moves focus with it, it types nothing.
        if !self.editable() || text == "\t" {
            return;
        }
        let range = range.map(|r| self.doc_range(&r));
        self.apply(window, cx, false, |this| {
            if this.editor.preedit().is_some() {
                this.editor.commit_preedit(text);
                return;
            }
            if let Some(r) = range {
                this.editor.select(r.start, r.end);
            }
            this.editor.insert_text(text);
        });
        // The closing `:` of a shortcode, typed: a step of its own, so undo gives the words back.
        if text == ":" {
            self.close_shortcode(window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() {
            return;
        }
        let range = range.map(|r| self.doc_range(&r));
        let selected = selected.map(|r| utf16_to_utf8(text, r.start)..utf16_to_utf8(text, r.end));
        self.apply(window, cx, false, |this| {
            if this.editor.preedit().is_none()
                && let Some(r) = range
            {
                this.editor.select(r.start, r.end);
            }
            this.editor.set_preedit(text, selected);
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let input = self.input_text();
        let laid = self.layout.as_ref()?;
        let scroll = point(laid.scroll_x, laid.scroll_y);
        let start = self.input_point(utf16_to_utf8(&input, range.start))?;
        let end = self
            .input_point(utf16_to_utf8(&input, range.end))
            .unwrap_or(start);
        let width = if end.y == start.y {
            end.x - start.x
        } else {
            laid.lengths.caret
        };
        Some(Bounds::new(
            element_bounds.origin + start - scroll,
            size(width.max(laid.lengths.caret), laid.line_height),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let range = self.doc_range(&range);
        let Some(laid) = self.layout.as_ref() else {
            return Vec::new();
        };
        let shift = element_bounds.origin - point(laid.scroll_x, laid.scroll_y);
        laid.selection_rects(range)
            .into_iter()
            .map(|r| Bounds::new(r.origin + shift, r.size))
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let doc = self.index_at(position)?;
        Some(utf8_to_utf16(&self.input_text(), self.doc_to_input(doc)))
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled || self.editor.preedit().is_some() {
            return;
        }
        let r = self.doc_range(&range);
        self.apply(window, cx, false, |this| this.editor.select(r.start, r.end));
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.input_text().encode_utf16().count())
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.editable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_count_surrogate_pairs() {
        let s = "a🙂é";
        assert_eq!(utf8_to_utf16(s, 5), 3);
        assert_eq!(utf16_to_utf8(s, 3), 5);
        assert_eq!(utf16_to_utf8(s, 99), s.len());
    }
}
