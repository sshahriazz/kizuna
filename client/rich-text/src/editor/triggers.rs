//! Typed triggers for menus (slice 1.5): `/` opens the command menu and `@`
//! the mention picker. Both work the same way: the sigil, then a query typed
//! right after it, with the caret at the end.
//!
//! A sigil counts only at the start of a line or after whitespace (so
//! `and/or` and `name@example.com` never open a menu), only in rich fields,
//! never in code, and never while the IME is composing.

use std::ops::Range;

use super::{Editor, Selection};
use crate::schema::{Mark, Marks, Mention, OBJECT};

/// Longest query a menu follows; past it the menu closes.
pub const MAX_QUERY: usize = 40;

/// Which menu a sigil opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TriggerKind {
    /// `/`: block commands and the command registry.
    Slash,
    /// `@`: people and channels.
    Mention,
}

impl TriggerKind {
    #[must_use]
    pub fn sigil(self) -> char {
        match self {
            Self::Slash => '/',
            Self::Mention => '@',
        }
    }
}

/// An open trigger: the sigil and query before the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    /// From the sigil to the caret, in bytes.
    pub range: Range<usize>,
    /// What was typed after the sigil.
    pub query: String,
}

impl Editor {
    /// The trigger the caret is typing, if any.
    #[must_use]
    pub fn trigger(&self) -> Option<Trigger> {
        if !self.config.rich || !self.sel.is_empty() || self.preedit.is_some() {
            return None;
        }
        let caret = self.sel.head;
        let line = self.doc.line_of(caret);
        if line.block.is_code() {
            return None;
        }
        let text = self.doc.slice(line.range.start..caret);
        let (at, sigil) = text
            .char_indices()
            .rev()
            .find(|&(_, c)| c == '/' || c == '@' || c.is_whitespace() || c == OBJECT)?;
        let kind = match sigil {
            '/' => TriggerKind::Slash,
            '@' => TriggerKind::Mention,
            _ => return None,
        };
        let before = text.get(..at).unwrap_or_default().chars().next_back();
        if before.is_some_and(|c| !c.is_whitespace()) {
            return None;
        }
        let start = line.range.start + at;
        if self.doc.marks_at(start + 1).has(Mark::Code) {
            return None;
        }
        let query = text.get(at + 1..).unwrap_or_default();
        if query.chars().count() > MAX_QUERY {
            return None;
        }
        Some(Trigger {
            kind,
            range: start..caret,
            query: query.to_owned(),
        })
    }

    /// Removes the trigger's text (before running the chosen command).
    pub fn remove_trigger(&mut self, trigger: &Trigger) {
        let range = trigger.range.clone();
        self.edit(|e| {
            e.doc.delete(range.clone());
            e.sel = Selection::caret(range.start);
        });
    }

    /// Replaces the trigger's text with a mention chip and a space, as one
    /// undo step.
    pub fn complete_mention(&mut self, trigger: &Trigger, mention: &Mention) {
        if !self.config.rich {
            return;
        }
        let at = trigger.range.start;
        let end = trigger.range.end;
        self.edit(|e| {
            e.doc.delete(at..end);
            e.doc.insert_mention(at, mention);
            let after = at + OBJECT.len_utf8();
            e.doc.insert_text(after, " ", &Marks::default());
            e.sel = Selection::caret(after + 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Trigger, TriggerKind};
    use crate::editor::tests::{rich, typed};
    use crate::schema::{Block, Mark, Mention};
    use crate::{Config, Editor};

    fn query(e: &Editor) -> Option<(TriggerKind, String)> {
        e.trigger().map(|t| (t.kind, t.query))
    }

    #[test]
    fn a_sigil_opens_a_trigger_only_at_a_word_start() {
        let mut e = rich("/");
        assert_eq!(query(&e), Some((TriggerKind::Slash, String::new())));
        typed(&mut e, "quo");
        assert_eq!(query(&e), Some((TriggerKind::Slash, "quo".into())));
        typed(&mut e, " ");
        assert_eq!(query(&e), None, "a space closes it");
        typed(&mut e, "hi @ja");
        let t = e.trigger().expect("mention");
        assert_eq!((t.kind, t.query.as_str()), (TriggerKind::Mention, "ja"));
        assert_eq!(&e.text()[t.range.clone()], "@ja");
        let mut e = rich("and/or name@example");
        assert_eq!(query(&e), None);
        e.move_to(3, false);
        assert_eq!(query(&e), None);
    }

    #[test]
    fn no_trigger_in_code_plain_fields_selections_or_ime() {
        let e = rich("`/x");
        assert_eq!(query(&e), None, "not after punctuation");
        let mut e = rich("");
        e.toggle_mark(Mark::Code);
        typed(&mut e, "/x");
        assert_eq!(query(&e), None, "inline code");
        let mut e = rich("");
        e.toggle_block(&Block::code());
        typed(&mut e, "/x");
        assert_eq!(query(&e), None, "code block");
        let mut e = Editor::new(Config::MULTI_LINE);
        e.insert_text("/x");
        assert_eq!(query(&e), None, "plain field");
        let mut e = rich("/x");
        e.select(0, 2);
        assert_eq!(query(&e), None, "selection");
        e.move_to(2, false);
        e.set_preedit("y", None);
        assert_eq!(query(&e), None, "composing");
    }

    #[test]
    fn completing_a_mention_is_one_undo_step() {
        let mut e = rich("hi @ja");
        let t: Trigger = e.trigger().expect("trigger");
        e.complete_mention(&t, &Mention::user("u1", "Jane"));
        assert_eq!(e.plain_text(), "hi @Jane ");
        assert_eq!(query(&e), None);
        assert!(e.undo());
        assert_eq!(e.text(), "hi @ja");
        let mut e = rich("/quote");
        let t = e.trigger().expect("trigger");
        e.remove_trigger(&t);
        e.turn_into(&Block::Quote);
        assert_eq!(e.debug_text(), "> \n");
    }
}
