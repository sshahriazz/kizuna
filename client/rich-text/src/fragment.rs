//! A piece of rich text outside any document: what paste produces (from HTML,
//! markdown or plain text), what copy and export read, and what a document is
//! built from. Lines are blocks; each line holds inline runs.

use crate::schema::{Block, Marks, Mention};

/// Inline content of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text { text: String, marks: Marks },
    Mention(Mention),
}

/// One block: its type and inline content (no newlines inside).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub block: Block,
    pub inlines: Vec<Inline>,
}

impl Line {
    #[must_use]
    pub fn new(block: Block) -> Self {
        Self {
            block,
            inlines: Vec::new(),
        }
    }

    /// Appends text, merging with the previous run when the marks match.
    /// Newlines and object characters are dropped (lines carry no breaks).
    pub fn push_text(&mut self, text: &str, marks: &Marks) {
        let text: String = text
            .chars()
            .filter(|c| !matches!(*c, '\n' | '\r' | crate::OBJECT))
            .collect();
        if text.is_empty() {
            return;
        }
        if let Some(Inline::Text {
            text: last,
            marks: m,
        }) = self.inlines.last_mut()
            && m == marks
        {
            last.push_str(&text);
            return;
        }
        self.inlines.push(Inline::Text {
            text,
            marks: marks.clone(),
        });
    }

    pub fn push_mention(&mut self, mention: Mention) {
        self.inlines.push(Inline::Mention(mention));
    }

    /// The line as plain text (mentions as "@label").
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for inline in &self.inlines {
            match inline {
                Inline::Text { text, .. } => out.push_str(text),
                Inline::Mention(m) => out.push_str(&m.display()),
            }
        }
        out
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inlines.is_empty()
    }
}

/// Lines of rich text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragment {
    pub lines: Vec<Line>,
}

impl Fragment {
    /// Plain text, one paragraph per line (`\r\n` and `\r` count as breaks).
    #[must_use]
    pub fn from_plain(text: &str) -> Self {
        let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
        let lines = normalised
            .split('\n')
            .map(|l| {
                let mut line = Line::default();
                line.push_text(l, &Marks::default());
                line
            })
            .collect();
        Self { lines }
    }

    /// Plain text: lines joined with `\n`, mentions as "@label".
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(Line::plain_text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(Line::is_empty)
    }

    /// Drops empty lines at the start and end (pasted HTML often has them).
    #[must_use]
    pub fn trimmed(mut self) -> Self {
        while self.lines.len() > 1 && self.lines.last().is_some_and(Line::is_empty) {
            self.lines.pop();
        }
        while self.lines.len() > 1 && self.lines.first().is_some_and(Line::is_empty) {
            self.lines.remove(0);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Mark;

    #[test]
    fn plain_text_splits_into_paragraphs_on_any_line_ending() {
        let f = Fragment::from_plain("a\r\nb\rc\n");
        assert_eq!(f.lines.len(), 4);
        assert_eq!(f.plain_text(), "a\nb\nc\n");
        assert_eq!(f.trimmed().lines.len(), 3);
    }

    #[test]
    fn runs_with_the_same_marks_merge() {
        let mut line = Line::default();
        let bold = Marks::default().with(Mark::Bold);
        line.push_text("he", &bold);
        line.push_text("llo", &bold);
        line.push_text(" you", &Marks::default());
        line.push_text("", &bold);
        assert_eq!(line.inlines.len(), 2);
        line.push_mention(Mention::user("1", "Mei"));
        assert_eq!(line.plain_text(), "hello you@Mei");
    }
}
